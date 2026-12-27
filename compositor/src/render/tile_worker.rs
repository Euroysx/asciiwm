use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::JoinHandle;

use calloop::LoopSignal;

use super::tile_chunks_tiff::{DecodedTile, TiffSource};

pub const N_WORKERS: usize = 6;

#[derive(Debug, Clone, Copy)]
pub struct TileRequest {
    pub lod: u32,
    pub cx: u32,
    pub cy: u32,
    pub aggregation: u32,
}

pub struct TileResponse {
    pub req: TileRequest,
    pub result: Result<DecodedTile, String>,
}

struct Queue {
    state: Mutex<QueueState>,
    cv: Condvar,
}

struct QueueState {
    pending: VecDeque<TileRequest>,
    shutdown: bool,
}

pub struct WorkerPool {
    queue: Arc<Queue>,
    responses: mpsc::Receiver<TileResponse>,
    workers: Vec<JoinHandle<()>>,
}

impl WorkerPool {
    pub fn spawn(path: PathBuf, loop_signal: LoopSignal) -> Result<Self, String> {
        let queue = Arc::new(Queue {
            state: Mutex::new(QueueState {
                pending: VecDeque::new(),
                shutdown: false,
            }),
            cv: Condvar::new(),
        });
        let (resp_tx, resp_rx) = mpsc::channel();
        let mut workers = Vec::with_capacity(N_WORKERS);

        for worker_id in 0..N_WORKERS {
            let worker_queue = Arc::clone(&queue);
            let resp_tx = resp_tx.clone();
            let path = path.clone();
            let loop_signal = loop_signal.clone();
            let spawned = TiffSource::open(&path)
                .map_err(|e| format!("tile worker {worker_id}: open: {e}"))
                .and_then(|source| {
                    std::thread::Builder::new()
                        .name(format!("asciiwm-tile-{worker_id}"))
                        .spawn(move || worker_loop(source, worker_queue, resp_tx, loop_signal))
                        .map_err(|e| format!("spawn tile worker {worker_id}: {e}"))
                });
            match spawned {
                Ok(handle) => workers.push(handle),
                Err(e) => {
                    shutdown_and_join(&queue, std::mem::take(&mut workers));
                    return Err(e);
                }
            }
        }

        Ok(Self {
            queue,
            responses: resp_rx,
            workers,
        })
    }

    pub fn enqueue(&self, req: TileRequest) {
        let mut s = self.queue.state.lock().unwrap();
        s.pending.push_back(req);
        self.queue.cv.notify_one();
    }

    pub fn try_recv(&self) -> Option<TileResponse> {
        self.responses.try_recv().ok()
    }

    pub fn drain_pending(&self) {
        let mut s = self.queue.state.lock().unwrap();
        s.pending.clear();
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        shutdown_and_join(&self.queue, std::mem::take(&mut self.workers));
    }
}

fn shutdown_and_join(queue: &Arc<Queue>, workers: Vec<JoinHandle<()>>) {
    {
        let mut s = queue.state.lock().unwrap();
        s.shutdown = true;
        s.pending.clear();
    }
    queue.cv.notify_all();
    for handle in workers {
        let _ = handle.join();
    }
}

fn worker_loop(
    mut source: TiffSource,
    queue: Arc<Queue>,
    resp_tx: mpsc::Sender<TileResponse>,
    loop_signal: LoopSignal,
) {
    loop {
        let req = {
            let mut s = queue.state.lock().unwrap();
            loop {
                if s.shutdown {
                    return;
                }
                if let Some(r) = s.pending.pop_front() {
                    break r;
                }
                s = queue.cv.wait(s).unwrap();
            }
        };
        let result = source.read_block(req.lod, req.cx, req.cy, req.aggregation);
        if resp_tx.send(TileResponse { req, result }).is_err() {
            return;
        }
        loop_signal.wakeup();
    }
}

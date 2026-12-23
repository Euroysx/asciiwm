
-- BEGIN infinitycastlewm (nested canvas)
hl.workspace_rule({ workspace = "special:castlewm-canvas", gaps_out = 0, gaps_in = 0 })
-- float: a tiled canvas would split the screen with any window that lands on
-- this workspace.
hl.window_rule({ match = { class = "^io[.]github[.]euroysx[.]InfinityCastleWM$" },
    workspace = "special:castlewm-canvas silent", float = true,
    size = { "(monitor_w)", "(monitor_h-44)" }, move = { "0", "44" },
    border_size = 0, rounding = 0 })
hl.bind("CTRL + SUPER + D", hl.dsp.exec_cmd("$HOME/.local/bin/castle-toggle"),
    {description = "Castle: Toggle infinite canvas"})
-- Only route shortcuts while the dedicated Castle window is active.
do
    local function onCanvas()
        local w = hl.get_active_window()
        return w and w.class == 'io.github.euroysx.InfinityCastleWM'
    end
    local function route(key, action, original, label, release)
        local inside = hl.dsp.exec_cmd('$HOME/.local/share/infinitycastlewm-hypr/launch --host ' .. action)
        hl.unbind(key)
        hl.bind(key, function()
            if onCanvas() then hl.dispatch(inside) else hl.dispatch(original) end
        end, { description = label, release = release or false })
    end
    -- Keep both Quickshell's normal action and its fallback outside Castle.
    -- The host picker cannot see the nested clipboard or its output geometry.
    local snipKey = 'SUPER + SHIFT + S'
    local snip = hl.dsp.exec_cmd('$HOME/.local/share/infinitycastlewm-hypr/castle snip')
    local region = hl.dsp.global('quickshell:regionScreenshot')
    local fallback = hl.dsp.exec_cmd('qs -c $qsConfig ipc call TEST_ALIVE || pidof slurp || hyprshot --freeze --clipboard-only --mode region --silent')
    hl.unbind(snipKey)
    hl.bind(snipKey, function()
        if onCanvas() then hl.dispatch(snip) else hl.dispatch(region) end
    end, {description = 'Utilities: Screen snip'})
    hl.bind(snipKey, function()
        if not onCanvas() then hl.dispatch(fallback) end
    end)
    route('SUPER + Return', 'terminal', hl.dsp.exec_cmd(terminal), 'App: Terminal')
    route('SUPER + T', 'terminal', hl.dsp.exec_cmd(terminal), 'App: Terminal')
    route('CTRL + ALT + T', 'terminal', hl.dsp.exec_cmd(terminal), 'App: Terminal')
    route('SUPER + E', 'files', hl.dsp.exec_cmd(fileManager), 'App: File manager')
    route('SUPER + W', 'web', hl.dsp.exec_cmd(browser), 'App: Browser')
    route('SUPER + C', 'code', hl.dsp.exec_cmd(codeEditor), 'App: Code editor')
    route('SUPER + X', 'editor', hl.dsp.exec_cmd(textEditor), 'App: Text editor')
    route('SUPER + Q', 'close', hl.dsp.window.close(), 'Window: Close')
    local search = hl.dsp.exec_cmd('qs -c $qsConfig ipc call search toggle || fuzzel')
    route('SUPER + Slash', 'keys', hl.dsp.global('quickshell:cheatsheetToggle'), 'Castle: Keyboard sheet')
    route('SUPER + SUPER_L', 'apps', search, 'Shell: Toggle search', true)
    route('SUPER + SUPER_R', 'apps', search, 'Shell: Toggle search', true)
end
-- END infinitycastlewm
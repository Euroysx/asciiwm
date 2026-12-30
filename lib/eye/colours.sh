#!/bin/bash
set -euo pipefail
echo 'static const struct { const char *name; unsigned rgb; } colours[] = {'
grep -oE "'[a-z]+': \('awm-[a-z]+', '#[0-9a-f]{6}'\)" "$(dirname "$0")/../awmlib.py" |
  sed -E "s/^'([a-z]+)'.*'#([0-9a-f]{6})'.*/    {\"\1\", 0x\2},/"
echo '    {0}};'

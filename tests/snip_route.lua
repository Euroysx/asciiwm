-- No compositor needed: exercise both callbacks bound to the same shortcut.
local actions, dispatched, focus = {}, {}, nil
local function identity(v) return v end
local function noop() end
hl = {
    workspace_rule = noop, window_rule = noop,
    get_active_window = function() return focus end,
    unbind = function(k) actions[k] = {} end,
    bind = function(k, fn)
        actions[k] = actions[k] or {}
        table.insert(actions[k], fn)
    end,
    dsp = {exec_cmd = identity, global = identity, window = {close = noop}},
    dispatch = function(cmd) table.insert(dispatched, cmd) end,
}
dofile(arg[1] or 'hypr/99-infinitecastlevm.lua')
local function press(window)
    focus, dispatched = window, {}
    for _, callback in ipairs(actions['SUPER + SHIFT + S']) do callback() end
    return dispatched
end
local inner = press({class = 'io.github.euroysx.InfiniteCastleVM'})
assert(#inner == 1 and inner[1] == '$HOME/.local/share/infinitecastlevm-hypr/castle snip')
for _, window in ipairs({false, {class = 'foot'}, {class = 'io.github.euroysx.InfiniteCastleVM2'}}) do
    local host = press(window or nil)
    assert(#host == 2 and host[1] == 'quickshell:regionScreenshot')
    assert(host[2]:find('pidof slurp || hyprshot', 1, true))
end
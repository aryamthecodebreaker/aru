// Your plan's limits, for Aru (claude_limits.rs). Claude Code hands them to its
// status line, but only a terminal has one: in the Claude app and VS Code Aru
// never heard of them.
//
// It only watches. All it keeps is how much of each limit is used and when that
// resets, in limits.json beside it: nothing you type, nothing Claude answers.

export function register(on) {
  on('session.measure', async ($, e, next) => {
    try {
      // Disconnected while this session was open: don't bring the folder back.
      const here = $.plugin.root
      if (e.rateLimits.length && (await $.fs.exists(here + '/.claude-plugin/plugin.json'))) {
        const rate_limits = Object.fromEntries(e.rateLimits.map((l) => [l.kind, { used_percentage: l.percentUsed, resets_at: l.resetsAt }]))
        // Whole or not at all: Aru may be reading it.
        const mine = `${here}/limits.${await $.session.id()}.tmp`
        await $.fs.write(mine, JSON.stringify({ rate_limits }))
        await $.fs.rename(mine, here + '/limits.json')
      }
    } catch {
      // The next turn tells it again.
    }
    return next(e)
  })
}

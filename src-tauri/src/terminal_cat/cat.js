// Dot, the cat from Aru's notch, in the row above Claude Code's prompt.
// Written by Aru when "Show in the terminal" is on in Settings > Dot, and taken
// away again when it's off (terminal_cat.rs).
//
// It only watches: every hook hands its event on untouched, nothing here reads
// what you type or what Claude answers, and the one file it opens is its own
// drawing, dot.json. It moves for a moment when something happens and then
// holds still, so a quiet terminal costs nothing.

const COLS = 9 // lights across one animal
const ROWS = 4 // text rows: eight lights, two to a row
const STAGE = 30 // the most columns it ever uses
const HOME = 2 // where it sits
const STEP = 150 // ms between two pictures
const SLEEPY = 60_000 // ms without a turn before it naps
const NONE = 0x01000000 // the terminal's own colour

let look = null // what Aru drew: { name, color, poses }; null draws nothing
let still = false // the person asked Claude Code for less motion
let steps = [] // pictures still to come: [pose, column, lift, words]
let now = ['stand', HOME, 0, '']
let ticking = null
let napping = null
let drawn = false // a terminal has asked for the picture at least once
let busy = false // a turn is running

/** What Aru last wrote, or nothing once the switch is off. */
async function wake($) {
  try {
    const v = JSON.parse(await $.fs.read($.plugin.root + '/dot.json'))
    const whole = ['stand', 'step', 'blink', 'crouch', 'nap'].every((p) => v.poses[p].length === 7 && v.poses[p].every((r) => /^[#.]{9}$/.test(r)))
    look = whole ? v : null
  } catch {
    look = null
  }
}

/** Play these pictures from here, and stay on the last one. */
function play($, next) {
  if (!drawn || !look) return
  steps = still ? next.slice(-1) : next
  if (!ticking) tick($)
}

function tick($) {
  now = steps.shift() ?? now
  $.ui.invalidate('ui.render')
  ticking = steps.length ? $.clock.after(STEP, () => tick($)) : null
}

function sleepSoon($) {
  napping?.cancel()
  napping = $.clock.after(SLEEPY, () => {
    if (!busy) play($, [['blink', HOME, 0, ''], ['stand', HOME, 0, ''], ['blink', HOME, 0, ''], ['nap', HOME, 0, 'z'], ['nap', HOME, 0, 'z Z'], ['nap', HOME, 0, 'z Z z']])
  })
}

const walkIn = () => Array.from({ length: 7 }, (_, i) => [i % 2 ? 'step' : 'stand', 14 - i * 2, 0, ''])
/** Paws on the keys, a few letters at a time. */
const typing = () => ['_', '<_', '</_', '</>_', '</>', '</> _', '</> <_', '</> </_', '</> </>_', '</> </>'].map((words, i) => [i % 2 ? 'crouch' : 'stand', HOME, 0, words])
const cheer = () => [['crouch', '*'], ['stand', '* .'], ['crouch', '. *'], ['stand', '* . *'], ['crouch', '. * .'], ['stand', '* . *'], ['blink', 'done'], ['stand', 'done']].map(([pose, words], i) => [pose, HOME, pose === 'stand' && i < 6 ? 1 : 0, words])
const puzzled = () => [['stand', ''], ['blink', ''], ['stand', '?'], ['blink', '?'], ['stand', '?']].map(([pose, words]) => [pose, HOME, 0, words])

/** A colour of the rainbow, for column `x`. */
function hue(x) {
  const h = (x / COLS) * 6
  const part = (n) => Math.round(255 * Math.min(1, Math.max(0, 1.2 - Math.abs(((h + n) % 6) - 3) + 0.8)))
  return (part(3) << 16) | (part(1) << 8) | part(5)
}

/** The picture as Raster cells: two lights share one character. */
function cells(columns) {
  const [pose, at, lift, words] = now
  const rows = look.poses[pose]
  const lit = (x, y) => x >= 0 && x < COLS && rows[y - 1 + lift]?.[x] === '#'
  const paint = look.color === 'rainbow' ? hue : () => parseInt((look.color || '#ffb000').slice(1), 16)
  const beside = [...(words || '')]
  const out = new Uint32Array(columns * ROWS * 3)
  for (let row = 0; row < ROWS; row++) {
    for (let col = 0; col < columns; col++) {
      const x = col - at
      const top = lit(x, row * 2)
      const bottom = lit(x, row * 2 + 1)
      const letter = row === 1 ? beside[x - COLS - 2] : undefined
      const char = top && bottom ? '█' : top ? '▀' : bottom ? '▄' : (letter ?? ' ')
      out.set([char.codePointAt(0), top || bottom ? paint(x) : letter ? paint(COLS / 2) : NONE, NONE], (row * columns + col) * 3)
    }
  }
  return new Uint8Array(out.buffer).toBase64()
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    await wake($)
    still = (await $.settings.read().catch(() => ({}))).prefersReducedMotion === true
    // The row is often drawn before this is read, and nothing else would ask for it again.
    $.ui.invalidate('ui.render')
    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    if (e.agentId === undefined) {
      busy = true
      napping?.cancel()
      // A new look, or the switch going off, shows from the next message on.
      await wake($)
      $.ui.invalidate('ui.render')
      play($, typing())
    }
    return next(e)
  })

  on('tool.call', async ($, e, next) => {
    if (busy && steps.length < 3) play($, typing())
    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    if (e.agentId === undefined) {
      busy = false
      play($, e.reason === 'answer' ? cheer() : puzzled())
      sleepSoon($)
    }
    return next(e)
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const columns = Math.min(STAGE, e.props.bodyColumns)
    // Only a terminal has Raster. A small one needs its rows for the talk.
    if (!look || e.surface !== 'terminal' || e.props.hasSurvey || columns < HOME + COLS || e.props.maxRows < ROWS || (e.viewport && e.viewport.rows < 20)) return next(e)
    if (!drawn) {
      drawn = true
      play($, [...walkIn(), ['blink', HOME, 0, look.name], ['stand', HOME, 0, look.name]])
      sleepSoon($)
    }
    const { Raster } = $.ui.resolve(e)
    return Raster({ key: 'dot', columns, rows: ROWS, cells: cells(columns) })
  })
}

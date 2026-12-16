const { test } = require('node:test')
const assert = require('node:assert/strict')

// Exercise the real decision handlers with a local stand-in for the proposal panel.
function panel(lang, status, stage) {
  let toolbar, close, focus, refreshed = 0
  const calls = []
  const hint = {textContent: stage === 'question' ? undefined : 'Review in terminal', before(node) { toolbar = node }}
  const choices = stage === 'question' ? ['answer-a', 'answer-b'] : ['approve', 'decline', 'changes']
  const commands = choices.map(choice => ({
    hidden: Boolean(stage),
    dataset: {review: 'factory.Example123 ' + (stage && stage !== 'question' ? stage + ' ' : '') + choice + ' proof'},
    previousElementSibling: hint,
    querySelector: () => ({textContent: choice})
  }))
  const dialog = {
    getAttribute: () => 'Task 8',
    addEventListener(event, callback) { if (event === 'close') close = callback }
  }
  global.document = {
    documentElement: {lang},
    querySelectorAll: () => [{querySelectorAll: () => []},
      {querySelectorAll: () => commands, closest: () => dialog}],
    createElement: tag => ({
      tag, children: [], setAttribute() {},
      replaceChildren(...items) {this.children = items},
      append(item) {this.children.push(item)},
      querySelectorAll(name) {return this.children.filter(item => item.tag === name)},
      focus() {focus = this}
    })
  }
  global.location = {pathname: '/session', reload() {refreshed++}}
  global.fetch = async (path, request) => {
    calls.push({path, request})
    return {status}
  }
  const script = require.resolve(require('node:path').resolve('src/bootstrap/team/board/board-review.js'))
  delete require.cache[script]
  require(script)
  return {toolbar, calls, close, hint, focus: () => focus, refreshed: () => refreshed}
}

test('cancel and closing the card cancel a pending choice without sending', () => {
  const ui = panel('pt-PT', 204)
  assert.equal(ui.toolbar.children[0].className, 'primary')
  assert.equal(ui.toolbar.children[1].className, undefined)
  ui.toolbar.children[2].onclick()
  assert.equal(ui.toolbar.children[0].textContent, 'changes · Task 8 · factory.Example123?')
  assert.equal(ui.focus().textContent, 'Cancelar')
  ui.focus().onclick()
  assert.equal(ui.focus(), ui.toolbar.children[2])
  ui.toolbar.children[1].onclick()
  ui.close()
  assert.equal(ui.toolbar.children[1].textContent, 'decline')
  assert.equal(ui.calls.length, 0)
})

test('only an explicit confirmation submits once and refreshes the board', async () => {
  const ui = panel('en', 204)
  ui.toolbar.children[0].onclick()
  const submit = ui.toolbar.children[2]
  assert.equal(submit.textContent, 'Confirm decision')
  assert.equal(submit.className, 'primary')
  assert.equal(ui.calls.length, 0)
  await Promise.all([submit.onclick(), submit.onclick()])
  assert.equal(submit.disabled, true)
  assert.deepEqual(ui.calls, [{path: '/session', request: {
    method: 'POST', mode: 'same-origin', redirect: 'error',
    headers: {'X-Factory-Review': 'factory.Example123 approve proof'}
  }}])
  assert.equal(ui.refreshed(), 1)
})

test('an uncertain result offers refresh without replaying a choice', async () => {
  const ui = panel('pt-PT', 409)
  ui.toolbar.children[1].onclick()
  await ui.toolbar.children[2].onclick()
  ui.close()
  assert.match(ui.toolbar.children[0].textContent, /Sem confirmação/)
  assert.equal(ui.focus().textContent, 'Atualizar')
  assert.equal(ui.refreshed(), 0)
  ui.focus().onclick()
  assert.equal(ui.calls.length, 1)
  assert.equal(ui.refreshed(), 1)
})

test('plan and test keep the terminal handoff and cancel independently', async () => {
  for (const stage of ['plan', 'qa']) {
    const ui = panel('en', 204, stage)
    assert.equal(ui.hint.textContent, 'Review in terminal')
    ui.toolbar.children[1].onclick()
    ui.focus().onclick()
    assert.equal(ui.calls.length, 0)
    ui.toolbar.children[0].onclick()
    await ui.toolbar.children[2].onclick()
    assert.equal(ui.calls[0].request.headers['X-Factory-Review'], 'factory.Example123 ' + stage + ' approve proof')
  }
})

test('a session-only question never suggests a terminal proposal command', () => {
  const ui = panel('en', 204, 'question')
  assert.equal(ui.hint.textContent, undefined)
  ui.toolbar.children[1].onclick()
  ui.focus().onclick()
  assert.equal(ui.calls.length, 0)
})

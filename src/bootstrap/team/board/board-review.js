const en = document.documentElement.lang === 'en'
const text = (pt, english) => en ? english : pt
for (const panel of document.querySelectorAll('.decision')) {
  const commands = [...panel.querySelectorAll('details[data-review]')]
  if (!commands.length) continue
  const area = document.createElement('div')
  area.className = 'choices'
  area.setAttribute('aria-live', 'polite')
  const dialog = panel.closest('dialog')
  const hint = commands[0].previousElementSibling
  if (!commands[0].hidden) hint.textContent = text('Também podes decidir no terminal.', 'You can also decide in the terminal.')
  hint.before(area)
  const button = (label, action, primary) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.textContent = label
    b.onclick = action
    if (primary) b.className = 'primary'
    area.append(b)
    return b
  }
  let busy = false
  function choices(focus) {
    area.replaceChildren()
    commands.forEach((command, i) => {
      const label = command.querySelector('summary').textContent
      const b = button(label, () => review(command, label, i), i === 0)
      if (i === focus) b.focus()
    })
  }
  function review(command, label, index) {
    const prompt = document.createElement('strong')
    const run = command.dataset.review.split(' ')[0]
    prompt.textContent = label + ' · ' + dialog.getAttribute('aria-label') + ' · ' + run + '?'
    area.replaceChildren(prompt)
    const cancel = button(text('Cancelar', 'Cancel'), () => choices(index))
    button(text('Confirmar decisão', 'Confirm decision'), async () => {
      if (busy) return
      busy = true
      for (const b of area.querySelectorAll('button')) b.disabled = true
      try {
        const response = await fetch(location.pathname, {
          method: 'POST', mode: 'same-origin', redirect: 'error',
          headers: {'X-Factory-Review': command.dataset.review}
        })
        if (response.status !== 204) throw new Error()
        location.reload()
      } catch {
        prompt.textContent = text('Sem confirmação. Atualiza o quadro e verifica a decisão antes de continuar.',
          'No confirmation. Refresh the board and check the decision before continuing.')
        area.replaceChildren(prompt)
        button(text('Atualizar', 'Refresh'), () => location.reload()).focus()
      }
    }, true)
    cancel.focus()
  }
  dialog.addEventListener('close', () => { if (!busy) choices() })
  choices()
}

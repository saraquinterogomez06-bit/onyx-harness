(() => {
  const body = document.body
  if (!body) return null
  const exclude = 'script,style,noscript,template,textarea,input,select,[contenteditable],[hidden],[aria-hidden=true]'
  const tree = document.createTreeWalker(body, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      const el = node.parentElement
      return !el || el.closest(exclude) || !el.getClientRects().length ||
        getComputedStyle(el).visibility !== 'visible' ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT
    }
  })
  let text = ''
  for (let i = 0; i < 5000 && text.length < 12000 && tree.nextNode(); i++) {
    const value = tree.currentNode.data.trim().replace(/\s+/g,' ')
    if (value) text += value.slice(0, 12000 - text.length) + '\n'
  }
  const structure = []
  for (const el of body.querySelectorAll('header,nav,main,article,h1,h2,h3,section,form,label,input,textarea,select,button,footer,[role]')) {
    if (structure.length >= 100) break
    if (!el.getClientRects().length || el.matches('input[type=password],input[type=hidden]')) continue
    const name = el.getAttribute('aria-label') || el.getAttribute('name') || el.getAttribute('role') || ''
    structure.push([el.localName, el.getAttribute('type'), name.slice(0, 90)].filter(Boolean).join(' · '))
  }
  return { title: document.title.slice(0,200), text: text.trim(), structure: structure.join('\n') }
})()

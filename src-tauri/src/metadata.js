(() => {
  const icon = document.querySelector('link[rel~="icon"][href]')
  const href = new URL(icon?.href || '/favicon.ico', location.href)
  // Only return a small raster. The privileged UI never loads an arbitrary remote image.
  if (href.origin === location.origin && window.__onyxIcon?.href !== href.href) {
    const cache = { href: href.href, png: '' }
    window.__onyxIcon = cache
    const image = new Image()
    image.onload = () => {
      try {
        const canvas = document.createElement('canvas')
        canvas.width = canvas.height = 32
        canvas.getContext('2d').drawImage(image, 0, 0, 32, 32)
        cache.png = canvas.toDataURL()
      } catch { /* redirect to another origin */ }
    }
    image.src = href.href
  }
  return { title: document.title.slice(0, 200), icon: window.__onyxIcon?.png || '' }
})()

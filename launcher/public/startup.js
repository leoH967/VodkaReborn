/* Independent of the module graph so a broken import cannot strand the splash. */
(() => {
  const panel = document.getElementById('startup-error')
  const detail = panel.querySelector('p')
  let ready = false
  const show = message => {
    if (ready) return
    detail.textContent = message
    panel.hidden = false
  }
  const timer = setTimeout(() => show('Startup is taking longer than expected. You can wait or retry.'), 15000)
  window.addEventListener('error', event => {
    if (event.message || event.target instanceof HTMLScriptElement) {
      show(event.message || 'The launcher interface could not load.')
    }
  }, true)
  window.addEventListener('launcher-failed', event => show(event.detail))
  window.addEventListener('launcher-ready', () => {
    ready = true
    clearTimeout(timer)
    panel.remove()
  }, { once: true })
  panel.querySelector('[data-retry]').onclick = () => location.reload()
  panel.querySelector('[data-close]').onclick = async () => {
    try {
      if (!await window.__TAURI_INTERNALS__.invoke('finish_close')) {
        show('Wait for the game or update to finish before closing.')
      }
    } catch (error) { show(String(error)) }
  }
})()

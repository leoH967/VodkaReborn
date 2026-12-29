// Match the last material while the launcher loads its saved configuration.
try {
  const material = localStorage.getItem('reborn-material') === 'tidal' ? 'tidal' : 'obsidian'
  document.documentElement.dataset.material = material
  document.documentElement.dataset.wall = localStorage.getItem('reborn-wall-' + material) === 'alternate' ? 'alternate' : 'v'
} catch { /* Default appearance. */ }

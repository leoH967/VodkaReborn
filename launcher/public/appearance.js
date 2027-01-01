// Match the last material while the launcher loads its saved configuration.
try {
  const saved = localStorage.getItem('reborn-material')
  const material = saved === 'tidal' || saved === 'void' ? saved : 'obsidian'
  document.documentElement.dataset.material = material
  const wall = localStorage.getItem('reborn-wall-' + material)
  document.documentElement.dataset.wall = wall === 'alternate' || wall === 'custom' ? wall : 'v'
} catch { /* Default appearance. */ }

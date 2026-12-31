// DOM, WebAssembly and network bindings. The Rust module owns view state,
// screen markup, calculations and commands.
const root = document.querySelector('#app')
const storage = sessionStorage
const staging = document.documentElement.dataset.staging === 'true'
const api = staging ? '/api/workout' : '/api/preview'
const pref = () => localStorage.getItem('repos-theme') || 'dark'
const media = matchMedia('(prefers-color-scheme: light)')
function theme() {
  document.documentElement.dataset.theme = pref() === 'system' ? (media.matches ? 'light' : 'dark') : pref()
}
theme()
media.onchange = theme
if (!staging && storage.getItem('signed-out') && location.pathname !== '/login') location.replace('/login')
const db = async () => {
  const response = await fetch(api)
  if (staging && response.status === 401) location.replace('/login')
  if (!response.ok) throw Error('Workout unavailable')
  return response.json()
}
const [{instance}, data] = await Promise.all([WebAssembly.instantiateStreaming(fetch('/ui.wasm')), db()])
const wasm = instance.exports
const encode = new TextEncoder(), decode = new TextDecoder()
const date = new Intl.DateTimeFormat('en-CA',{timeZone:'America/Los_Angeles'})
function send(event, extra) {
  const fields = {}
  for (const el of root.querySelectorAll('[name]')) {
    if (el.type === 'checkbox') fields[el.value === 'on' ? el.name : el.value] = el.checked
    else fields[el.name] = el.value
  }
  const input = encode.encode(JSON.stringify({
    event, fields, path:location.pathname, query:Object.fromEntries(new URLSearchParams(location.search)),
    theme:pref(), now:Date.now(), today:date.format(new Date()), key:crypto.randomUUID(),
    seconds:Number(storage.getItem('seconds')),rest:Number(storage.getItem('rest')), ...extra
  }))
  const ptr = wasm.reserve(input.length)
  new Uint8Array(wasm.memory.buffer,ptr,input.length).set(input)
  const length = wasm.dispatch()
  return JSON.parse(decode.decode(new Uint8Array(wasm.memory.buffer,wasm.output(),length)))
}
function fit(el){
  if (!el.offsetWidth) return
  el.style.height='auto'
  el.style.height=el.scrollHeight+el.offsetHeight-el.clientHeight+'px'
}
function tick(){
  for (const ring of root.querySelectorAll('[data-ring]')) {
    const remaining = Math.max(0,ring.dataset.ring-Date.now())
    ring.setAttribute('stroke-dashoffset',150.8*Math.max(0,1-remaining/(ring.dataset.seconds*1000)))
  }
  for (const el of root.querySelectorAll('[data-clock],[data-rest]')) {
    const time = wasm.elapsed(BigInt(el.dataset.clock ? Date.now()-el.dataset.clock : el.dataset.rest-Date.now()+999))
    el.textContent = Math.floor(time/60)+':'+String(time%60).padStart(2,'0')
    if (el.dataset.rest && !time && storage.getItem('rest')!=='0') {
      storage.setItem('rest','0')
      dispatch('expired')
    }
  }
}
async function run(event, extra = {}) {
  if (staging && event === 'logout') {
    const response = await fetch('/api/auth/signout',{method:'POST'})
    if (!response.ok) throw Error('Sign out failed')
    storage.removeItem('rest')
    return location.replace('/login')
  }
  let result = send(event,extra)
  if (result.write) {
    // The unnamed password input never enters the generic fields or Wasm state.
    if (result.write.op === 'ai-link') {
      const field = root.querySelector('#ai-key')
      if (!field?.value.trim()) return
      result.write.key = field.value.trim()
      field.value = ''
    }
    const response = await fetch(api,{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(result.write)})
    if (staging && response.status === 401) return location.replace('/login')
    const answer = await response.json()
    result = send('response',{result:answer, op:result.write.op, data:await db()})
    if (result.seconds != null) storage.setItem('seconds',result.seconds)
    if (result.rest != null) result = {...result,...send('',{rest:result.rest})}
  }
  if (result.signed === true) storage.removeItem('signed-out')
  if (result.signed === false) storage.setItem('signed-out','yes')
  if (result.go) return location.assign(result.go)
  if (result.theme) { localStorage.setItem('repos-theme',result.theme); theme() }
  if (result.rest != null) storage.setItem('rest', result.rest)
  for (const el of root.querySelectorAll('[data-bind]')) {
    const text=result.text?.[el.dataset.bind]
    if (text!=null) el.textContent=text
  }
  for (const el of root.querySelectorAll('[data-label]')) {
    const value=result.labels?.[el.dataset.label]
    if (value) el.setAttribute('aria-label',value)
  }
  if (!result.html) return
  const scroll = () => [...root.querySelectorAll('[class*="overflow-y-auto"]')]
  const offsets = scroll().map(el=>el.scrollTop)
  root.innerHTML = result.html
  root.querySelectorAll('textarea.resize-none').forEach(fit)
  scroll().forEach((el,i)=>{el.scrollTop=offsets[i]||0})
  root.querySelector('[data-search]')?.dispatchEvent(new Event('input',{bubbles:true}))
  const dialog = root.querySelector('dialog')
  if (dialog) {
    dialog.showModal()
    dialog.querySelector('input,textarea')?.focus()
    dialog.oncancel = () => dispatch('close')
  }
  tick()
}
let queue = Promise.resolve()
function dispatch(event,extra) {
  queue = queue.then(()=>run(event,extra)).catch(error=>{
    console.error(error)
    const alert = document.createElement('div')
    alert.setAttribute('role','alert')
    alert.className = 'fixed top-0 bg-card text-danger p-4 z-50'
    alert.textContent = 'Could not apply the change. Reload to check your session.'
    root.append(alert)
  })
}
root.addEventListener('click',e=>{
  const el=e.target.closest('[data-do]')
  if (el) {
    e.preventDefault()
    if(el.hasAttribute('data-once')) el.disabled=true
    dispatch(el.dataset.do)
  }
})
root.addEventListener('submit',e=>{if(e.target.hasAttribute('data-plan'))return;e.preventDefault();dispatch(e.target.querySelector('[data-do]').dataset.do)})
root.addEventListener('keydown',e=>{
  if(e.key==='Enter' && (e.target.dataset.enter || e.target.getAttribute('role')==='button')){
    e.preventDefault();dispatch(e.target.dataset.enter||e.target.dataset.do)
  }
})
root.addEventListener('focusout',e=>{if(e.target.dataset.blur)dispatch(e.target.dataset.blur,{value:e.target.value})})
root.addEventListener('input',e=>{
  if (e.target.id==='ai-key') root.querySelector('[data-do="ai-link"]').disabled=!e.target.value.trim()
  if (e.target.matches('textarea.resize-none')) fit(e.target)
  if (e.target.nextElementSibling?.matches('button[disabled],button[data-do]') && e.target.type!=='checkbox')
    e.target.nextElementSibling.disabled=!e.target.value
  if (e.target.hasAttribute('data-search')) for (const el of root.querySelectorAll('[data-do^="choose:"]'))
    el.style.display=el.textContent.toLowerCase().includes(e.target.value.toLowerCase())?'':'none'
})
window.addEventListener('pageshow',e=>{if(e.persisted)location.reload()})
setInterval(tick,250)
await run('',{data})

// Show saved readings first. Never replace an in-progress workout or chat draft.
if (staging && data.oura?.available && data.oura.connected && ['/','/recovery'].includes(location.pathname)) {
  const refresh = async () => {
    const response = await fetch(api,{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({op:'oura-refresh'})})
    if (!response.ok || location.pathname !== '/recovery' || !(await response.json()).refreshed) return
    const updated = await db()
    if (updated.profile.id === data.profile.id) dispatch('',{data:updated})
  }
  refresh().catch(()=>{}) // Manual refresh displays errors. Keep cached readings on an outage.
}

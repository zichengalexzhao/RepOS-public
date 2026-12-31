// Invoke through ops/review api, in its own disposable cluster.
const assert = require('node:assert/strict')
const origin = 'http://127.0.0.1:'+(process.env.REPOS_PORT||3782)
const url = origin + '/api/preview'
const read = async () => (await fetch(url)).json()
async function send(body, status = 200) {
  const response = await fetch(url, {
    method: 'POST', headers: {origin, 'content-type':'application/json'}, body: JSON.stringify(body)
  })
  const result = await response.json()
  assert.equal(response.status, status, JSON.stringify(result))
  return result
}
async function run() {
  const seed = await read()
  assert.equal(seed.revision, 1)
  const date = '2024-01-02'
  const start = {op:'start',date,routineDayId:1}
  await send({...start,date:'2024-02-30'},400)
  const stale = await send(start)
  const other = await send({...start,routineDayId:2})
  await send({op:'finish',sessionId:stale,routineDayId:1},400)
  const pushUp = seed.days[1].items[0].exerciseId
  const unloaded = {op:'log',exerciseId:pushUp,routineDayId:2,sessionId:other,reps:8,weightKg:null,idempotencyKey:'push'}
  const row = await send(unloaded)
  assert.equal(row.weightKg,null)
  await send(start,400)
  await send({op:'undo',id:row.id})
  await send(unloaded,400)
  assert.equal(await send({op:'finish',sessionId:other,routineDayId:2}),'discarded')
  const sessionId = await send(start)
  const [a,b,c] = seed.days[0].items.map(x=>x.exerciseId)
  const tap = {op:'log',sessionId,routineDayId:1,exerciseId:c,substitutedForExerciseId:a,reps:8,weightKg:20,idempotencyKey:'a'}
  await send({...tap,weightKg:0},400)
  const repeat = await Promise.all([send(tap),send(tap),send(tap)])
  assert.equal(new Set(repeat.map(r=>r.id)).size,1)
  const distinct = await Promise.all(['b','c','d'].map(idempotencyKey=>send({...tap,idempotencyKey})))
  assert.deepEqual(distinct.map(r=>r.setNumber).sort(),[2,3,4])
  assert.equal((await send({...tap,substitutedForExerciseId:b,idempotencyKey:'e'})).setNumber,1)
  await send({op:'undo',id:repeat[0].id},400)
  await send({op:'finish',sessionId,routineDayId:1})
  await send({...tap,idempotencyKey:'late'},400)
  const before = (await read()).sessions.at(-1)
  await new Promise(resolve=>setTimeout(resolve,100))
  await send({op:'resume',sessionId,routineDayId:1})
  assert.ok((await read()).sessions.at(-1).startedAt-before.startedAt>=90)
  const note = {op:'note',date,exerciseId:a,note:'first'}
  await send(note)
  await send({...note,date:'2024-01-03',note:'second'})
  await send({...note,note:''})
  assert.deepEqual((await read()).notes.map(n=>n.note),['second'])
  const edit = {op:'edit',dayId:1,version:1,weekday:seed.days[1].weekday,label:'Moved',
    items:[{exerciseId:a,sets:3,repMin:8,repMax:12,weightKg:20,rest:null,notes:'keep'}]}
  assert.equal((await send(edit)).status,'weekday-taken')
  assert.deepEqual((await read()).days,seed.days)
  await send({...edit,unscheduleOthers:true})
  await send(edit,400)
  const moved = await read()
  assert.equal(moved.days[1].weekday,null)
  assert.equal(moved.days[0].items[0].notes,'keep')
  await send({op:'activate',programId:1,spec:{meta:{status:'ARCHIVED'},week:[{label:'old',exercises:[]}],program:{name:'old'}}},400)
  assert.deepEqual(await read(),moved)
  console.log('Concurrent taps, stale writes, substitutions, loads, timing, notes, edits and archived plans passed')
}
run().catch(e=>{console.error(e);process.exitCode=1})

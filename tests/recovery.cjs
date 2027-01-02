const {chromium}=require('playwright')
const fs=require('fs'),path=require('path')
// The fixture is local. No API credentials, model traffic or cloud storage.
const sources=['Alpha','Beta','Gamma'].map((name,i)=>({
  id:'provider-'+i,name,base_url:'http://127.0.0.1:8080/v1',signup_url:'https://example.org',
  models:[{model_id:'model-'+i,display_name:'Example '+i,supports_tools:true,context_window:8192}]
}))
const out=process.env.CAPTURE_DIR
;(async()=>{
 const build=require(path.resolve('node_modules/esbuild'))
 const code=build.buildSync({nodePaths:[path.resolve("node_modules")],stdin:{contents:"import React from 'react';import {createRoot} from 'react-dom/client';import {mockIPC,mockWindows} from '@tauri-apps/api/mocks';import {emit} from '@tauri-apps/api/event';import App from './src/App';window.demo={React,createRoot,mockIPC,mockWindows,emit,App}",resolveDir:path.resolve(process.env.APP_DIR || '.'),loader:'tsx'},bundle:true,loader:{'.css':'empty','.woff2':'empty','.svg':'dataurl'},jsx:'automatic',format:'iife',write:false,define:{'process.env.NODE_ENV':'"production"'}}).outputFiles[0].text
 console.log("bundled",code.length)
 const browser=await chromium.launch({channel:'msedge',headless:true,args:['--disable-gpu']})
 try{
 console.log('browser');const page=await browser.newPage({viewport:{width:1160,height:900}})
 page.on('pageerror',e=>{throw e})
 page.on('console',e=>{if(e.type()==='error')console.log(e.text().slice(0,200))})

 await page.route('**/*',route=>{
   const name=path.basename(new URL(route.request().url()).pathname)
   if(name.endsWith('.woff2') && fs.existsSync(path.resolve('dist/assets',name))) {
     return route.fulfill({path:path.resolve('dist/assets',name),contentType:'font/woff2'})
   }
   return route.fulfill({status:204})
 })
 await page.route('http://127.0.0.1:1439/',route=>route.fulfill({contentType:'text/html',body:'<!DOCTYPE html><body></body>'}))
 await page.goto('http://127.0.0.1:1439/')
 await page.setContent('<!doctype html><html lang="es"><body></body></html>')
 await page.addStyleTag({path:path.resolve('dist/assets',fs.readdirSync('dist/assets').find(f=>f.endsWith('.css')))})
 await page.evaluate(()=>{window.isTauri=true;window.__TAURI_INTERNALS__={};window.__TAURI_INTERNALS__.metadata={currentWindow:{label:'main'},currentWebview:{label:'main'}}})
 await page.addScriptTag({content:code})
 await page.evaluate(async list=>{
 const {React,createRoot,mockIPC,mockWindows,emit,App}=window.demo
 document.body.innerHTML='<div id="root"></div>'
 const h=React.createElement
 const keys=list.slice(0,3).map((p,i)=>({provider_id:p.id,label:'Key #1',id:String(i)}))
 const pool={name:'Free Pool',strategy:'Cascade',members:keys.map((k,i)=>({...k,model_id:list[i].models[0].model_id,key_id:k.id,priority:i,enabled:true}))}
 const root=createRoot(document.querySelector('#root'))
 const cfg={providers:[],free_providers:list,catalog:{keys,pools:[pool]},roles:[pool.name,'auto',pool.name,'auto'],pool_status:{health:{},pool:pool.name,current:'0'}}
 Object.assign(cfg,{workspace:'D:/Example',stage:'workspace',eula_accepted:true,nda_accepted:false,providers:[{name:'Free Pool',format:'pool',available:true}],pro:false,savings:null,license:null,warning:null,ask_approval:false})
 window.handlerEvents=[]
 mockWindows('main')
 mockIPC(async (cmd,args)=>{
    window.handlerEvents.push(cmd)
    if(cmd==='get_config')return cfg
    if(cmd==='pool_status')return cfg.pool_status
    if(cmd==='send_message')return 17
    if(cmd.includes('summary'))return {workspace:cfg.workspace,files:1,languages:[],root:cfg.workspace,path:cfg.workspace,extensions:[]}
    if(cmd==='trial_mode')return false
    return []
 },{shouldMockEvents:true})
 window.showBackup=()=>emit('pool-health',{pool:pool.name,current:'1',health:{'0':{state:'Cooldown',until_epoch_ms:Date.now()+60000,reason:'HTTP 429'}}});window.fire=async event=>emit('harness-event',{task_id:17,...event})
 root.render(h(App))
 },sources)
 page.setDefaultTimeout(12000)
 const composer=page.locator('.composer textarea').first()
 await page.waitForTimeout(1200)
 await composer.fill('Add a retry limit to the client and run the tests.')
 await composer.press('Enter')
 await page.waitForFunction(()=>window.handlerEvents.includes('send_message'))
 const fire=async msg=>{await page.evaluate(ev=>window.fire(ev),msg);await page.waitForTimeout(220)}
 const turn=page.locator('#task-17')
 const assert=require('node:assert')
 const answer='I found the retry loop in src/client.ts. '
 async function capture(label){
   await page.waitForTimeout(300)
   const size=await page.evaluate(()=>[innerWidth,document.documentElement.scrollWidth])
   assert(size[0]===size[1])
   if(out) await page.screenshot({path:path.join(out,'v025-'+label+'.png')})
 }

 const read=()=>page.evaluate(async()=> {
    const db=await new Promise(resolve=>{const r=indexedDB.open('onyx.conversations');r.onsuccess=()=>resolve(r.result)})
    return new Promise(resolve=>{const r=db.transaction('chats').objectStore('chats').getAll();r.onsuccess=()=>resolve(r.result)})
 })
 await fire({type:'progress',state:{name:'scouting'}})
 await page.evaluate(async () => {
    for (let i=0;i<40;i++) {
      await window.fire({type:'text',text:'abcd'})
      await new Promise(resolve=>setTimeout(resolve,50))
    }
 })
 const committed=(await read())[0].turns[0].text
 console.log('saved bytes after 40 x 50 ms:',committed.length)
 assert((await turn.innerText()).includes('abcd'.repeat(40)))
 if(process.argv.includes('--baseline')) return
 assert(committed.length>0)
 await fire({type:'text',text:answer})
 await fire({type:'file_changed',path:'src/client.ts'})
 await fire({type:'pool_draft',delta:'I will restart everything.'})
 await capture('streaming')
 await page.evaluate(async()=>{await window.showBackup();await window.fire({type:'pool_draft',delta:null});await window.fire({type:'pool_draft',delta:'I will check the current diff first.'})})
 await capture('failover')
 const snapshot=JSON.stringify(await read())
 assert(snapshot.includes('retry loop') && !snapshot.includes('restart everything') && !snapshot.includes('current diff'))
 await fire({type:'text',text:'I will check the current diff first.'})
 assert((await turn.innerText()).split('current diff').length===2)
 await fire({type:'progress',state:{name:'verifying'}})
 await fire({type:'intervention',detail:'Connection interrupted while checking the tests.'})
 await fire({type:'finished',success:false})
 await capture('interrupted')
 await turn.locator('button').filter({hasText:'Prepare follow-up'}).click()
 await composer.evaluate(el=>el.scrollTop=0)
 await capture('review')
 const draft=await composer.inputValue()
 assert(draft.includes('src/client.ts') && draft.includes('Add a retry limit') && !draft.includes('restart everything'))
 assert(await page.evaluate(()=>window.handlerEvents.filter(x=>x==='send_message').length===1))
 await composer.fill('keep this edit')
 assert(await turn.getByText('Prepare follow-up').count()===0)
 assert((await read())[0].turns[0].done===false)
 await composer.fill('')
 await turn.getByText('Prepare follow-up').waitFor()
 console.log('verified recovery, persisted text, no duplicate, draft protected, one send')
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)})

import {chromium} from 'playwright-core'
import {spawn} from 'node:child_process'
import {mkdtempSync,existsSync,readFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {X509Certificate,createHash} from 'node:crypto'
import net from 'node:net'
import assert from 'node:assert/strict'
import {setTimeout as sleep} from 'node:timers/promises'

const user=mkdtempSync(join(tmpdir(),'akv-browser-'))
const listener=net.createServer()
await new Promise(r=>listener.listen(0,'127.0.0.1',r))
const port=listener.address().port
await new Promise(r=>listener.close(r))
const server=spawn(process.argv[2],['--web-ui'],{stdio:'inherit',windowsHide:true,env:{...process.env,AKV_PORT:String(port),AKV_DATA_DIR:user}})
let browser
try{
 const path=join(user,'localhost.pem')
 for(let i=0;i<100&&!existsSync(path);i++)await sleep(100)
 const cert=new X509Certificate(readFileSync(path))
 const spki=createHash('sha256').update(cert.publicKey.export({type:'spki',format:'der'})).digest('base64')
 browser=await chromium.launch({channel:process.env.AKV_BROWSER??'msedge',args:['--ignore-certificate-errors-spki-list='+spki]})
 const page=await browser.newPage()
 page.on("pageerror",e=>console.error(e.message))
 page.on("response",r=>console.log(r.status(),r.url()))
 page.setDefaultTimeout(10000)
 await page.goto('https://127.0.0.1:'+port+'/admin/')
 await page.locator('.ready').waitFor()
 await page.locator('.primary.end').click()
 await page.locator('[name=name]').fill('web-demo')
 await page.locator('[name=value]').fill('test')
 await page.locator('form .primary').click()
 await page.locator('.value button').click()
 await page.getByText('test',{exact:true}).waitFor()
 assert.equal(await page.evaluate(async()=> (await fetch('/admin/api/list',{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'})).status),403)
 await page.getByRole('button',{name:'Keys',exact:true}).click()
 await page.getByText('新建密钥').waitFor()
 await page.getByRole('button',{name:'Certificates',exact:true}).click()
 await page.getByText('新建证书').waitFor()
 console.log('Browser: pinned TLS, administration, custom-header check and navigation passed')
}finally{await browser?.close();server.kill()}

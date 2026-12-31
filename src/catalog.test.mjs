import assert from 'node:assert/strict'
import { readFileSync, existsSync } from 'node:fs'
import { test } from 'node:test'
const catalog = JSON.parse(readFileSync(new URL('./catalog.json',import.meta.url), 'utf8'))
const unique = key => new Set(catalog.map(row=>row[key].trim().toLowerCase()))
const categories = ['dev','db','work','cloud','design','pay']

test('catalog identifiers, endpoints, evidence, configuration and icons',()=>{
  assert.ok(catalog.length>=250)
  for(const key of ['id','name','target']){
    assert.equal(unique(key).size,catalog.length,key)
  }
  for(const item of catalog){
    for(const key of ['id','name','provider','description','requirements','category','auth','kind','source','icon','reviewed','target','transport']){
      assert.ok(item[key]?.trim(),item.id+' '+key)
    }
    assert.ok(categories.includes(item.category))
    assert.ok(['community','official','reference'].includes(item.kind))
    assert.match(item.reviewed,/^\d{4}-\d\d-\d\d$/)
    assert.ok(Number.isFinite(Date.parse(item.reviewed)))
    for(const u of [item.source,item.credentials].filter(Boolean)){
      const url=new URL(u)
      assert.equal(url.protocol,'https:')
      assert.ok(!url.username&&!url.password)
    }
    if(item.brand){
      assert.match(item.brand,/^[a-z0-9-]+$/)
      assert.ok(existsSync(new URL('../public/brands/'+item.brand+'.svg',import.meta.url)))
    }else assert.equal(item.icon,item.category)
    if(item.transport==='stdio'){
      assert.match(item.target,/^(npx -y |uvx |docker run --rm -i )/)
      assert.doesNotMatch(item.target,/[;<>|&\r\n]/)
      if(item.target.startsWith('npx'))assert.match(item.target,/@\d+\.\d+\.\d+/)
      if(item.target.startsWith('uvx'))assert.match(item.target,/==\d+\.\d+\.\d+/)
    }else{
      const url=new URL(item.target)
      assert.equal(url.protocol,'https:')
      assert.ok(!url.username&&!url.password&&!url.hash)
      assert.doesNotMatch(item.target,/[{}<>\s]/)
      assert.equal(item.transport,'streamable-http')
    }
    assert.ok(['ok','credentials','untested'].includes(item.check))
    assert.ok(Array.isArray(item.fields)&&Array.isArray(item.args))
  }
})

test('filters have results and all requested integrations are searchable',()=>{
  for(const cat of categories)assert.ok(catalog.some(e=>e.category===cat))
  const text=catalog.map(e=>[e.name,e.description,e.provider,e.target].join(' ').toLowerCase()).join('\n')
  for(const term of ['GitHub','GitLab','Filesystem','PostgreSQL','MySQL','SQLite','Supabase','Firebase','MongoDB','Redis','Docker','Kubernetes','AWS','Cloudflare','Vercel','Netlify','Google Drive','Gmail','Google Calendar','Notion','Slack','Discord','Linear','Jira','Confluence','Figma','Stripe','Shopify','Playwright','Puppeteer','Brave Search','Tavily','Fetch','Memory','Sequential Thinking','Sentry','Datadog','Grafana','Prisma','Neon','Turso','Upstash','Twilio','OpenAI','Anthropic','Hugging Face']){
    assert.ok(text.includes(term.toLowerCase()),term)
  }
  assert.ok(catalog.some(e=>e.description.toLowerCase().includes('pull request')))
  assert.ok(catalog.some(e=>e.es.includes('incidencias')))
  console.log('catalog',catalog.length,Object.fromEntries(['ok','credentials','untested'].map(status=>[status,catalog.filter(e=>e.check===status).length])))
})

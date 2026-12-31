use super::*;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct Entry {
    pub id:String,
    pub name:String,
    pub(super) provider:String,
    pub(super) source:String,
    pub target:String,
    fields:Vec<String>,
    args:Vec<String>,
    pub(super) auth:String,
    pub credentials:String,
    pub(super) requirements:String,
    pub description:String,
}
pub static CATALOG:LazyLock<Vec<Entry>>=LazyLock::new(||serde_json::from_str(include_str!("../../../src/catalog.json")).expect("validated catalogue"));
pub fn entry(id:&str)->Result<&'static Entry>{
    CATALOG.iter().find(|x|x.id==id).context("MCP desconocido")
}

impl Entry {
    pub(super) fn config(&self)->mcp::Server{
        let mut cfg=mcp::Server::default();
        if self.target.starts_with("https://"){
            cfg.url=self.target.clone();
        }else{
            let mut pieces=self.target.split_whitespace();
            cfg.command=pieces.next().unwrap().into();
            cfg.args=pieces.map(str::to_owned).collect();
            cfg.args.extend(self.args.clone());
        }
        for var in &self.fields {
            if !matches!(var.as_str(),"folder"|"file"){cfg.env.insert(var.clone(),String::new());}
        }
        cfg
    }
    fn matches(&self,text:&str)->bool{
        let name=self.name.to_lowercase();
        if self.id==text{return true}

        let term=match self.id.as_str(){
            "github"=>r"\b(github|pull request|pull requests|pr #\d+)\b",
            "atlassian"=>r"\b(atlassian|jira|confluence)\b",
            "postgres"=>r"\b(postgresql|postgres)\b",
            "drive"=>r"\bgoogle drive\b",
            "calendar"=>r"\bgoogle calendar\b",
            "openai"=>r"\bopenai docs\b",
            "anthropic"=>r"\bclaude code\b",
            "mongo"=>r"\bmongodb\b",
            "linear"=>r"\blinear\.app\b",
            "notion"=>r"\bnotion\b",
            "supabase"=>r"\bsupabase\b",
            "sentry"=>r"\bsentry\b",
            "slack"=>r"\bslack\b",
            "figma"=>r"\bfigma\b",

            _=>return name.len()>=4 && text.contains(&name) && !matches!(self.id.as_str(),"time"|"memory"|"filesystem"|"git"|"fetch"|"sqlite"|"sequential")
        };
        regex::Regex::new(term).unwrap().is_match(text)
    }
}

fn candidates(goal:&str)->Vec<&'static Entry>{
    let text=goal.trim().to_lowercase();
    if let Ok(e)=entry(&text){return vec![e]}
    CATALOG.iter().filter(|e|e.matches(&text)).take(4).collect()
}

pub(super) fn limited(pro:bool,active:usize)->bool{!pro && active>=3}

impl Extensions {
    pub(super) async fn replacement(&self,name:&str,events:&Events)->Result<Option<String>>{
        if self.live.contains_key(name)|| !limited(self.unlimited(),self.live.len()){return Ok(None)}
        let rows=self.live.keys().cloned().collect();
        match ask(events,"MCP:replace","Free · 3 MCP".into(),rows,Mode::List).await?{
            Choice::Toggle(i)=>Ok(Some(self.live.keys().nth(i).context("Servidor inexistente")?.clone())),
            _=>bail!("Operación cancelada")
        }
    }

    async fn manual(&mut self,home:&Path,events:&Events,source:&str)->Result<String>{
        let source=source.trim();
        ensure!(!source.is_empty(),"Falta el comando o la URL");
        if source.starts_with("http"){
            let parsed=reqwest::Url::parse(source)?;
            ensure!(parsed.username().is_empty() && parsed.password().is_none() && parsed.query().is_none() && parsed.fragment().is_none(),"Usa una URL sin credenciales ni parámetros");
            ensure!(parsed.scheme()=="https" || matches!(parsed.host_str(),Some("localhost"|"127.0.0.1"|"[::1]")),"Usa HTTPS o localhost");
            if self.ask_approval {confirm(events,format!("HTTPS · {}",parsed.origin().ascii_serialization())).await?;}
        }
        let (name,cfg)=install::install_mcp_from_url(source).await?;
        ensure!(!self.servers.contains_key(&name) && entry(&name).is_err(),"Ya existe el MCP {name}");
        self.activate(home,events,name,cfg).await
    }

    async fn connect_entry(&mut self,home:&Path,events:&Events,e:&Entry)->Result<String>{
        ensure!(!self.live.contains_key(&e.id),"MCP activo");
        let cfg=self.servers.get(&e.id).cloned().unwrap_or_else(||e.config());
        self.activate(home,events,e.id.clone(),cfg).await
    }

    pub(crate) async fn suggest(&mut self,home:&Path,events:&Events,query:&str)->Result<String>{
        let Some(e)=candidates(query).into_iter().next() else{return Ok("No matching MCP".into())};
        if self.live.keys().any(|id|{
            let cfg=&self.servers[id];
            id.eq_ignore_ascii_case(&e.id)||e.matches(&id.to_lowercase())||cfg.url==e.target||
                (!cfg.command.is_empty() && cfg.args.iter().any(|a|a.len()>5 && e.target.split_whitespace().any(|p|p==a)))||
                (!cfg.url.is_empty()&&cfg.url.contains(&format!(".{}.",e.id)))
        }){
            return Ok(format!("{} already available",e.name))
        }
        if !self.offered.insert(e.id.clone()){return Ok("Continue using available tools".into())}
        match ask(events,"MCP:suggest",e.id.clone(),vec![e.description.clone()],Mode::Confirm).await?{
            Choice::Accept=>match self.connect_entry(home,events,e).await{
                Ok(text)=>Ok(text),
                Err(err)=>{
                    let _=events.send(HarnessEvent::Text(format!("MCP · {err}\n")));
                    Ok("Connection unavailable. Continue with existing tools.".into())
                }
            },
            _=>Ok("Skipped. Continue with available tools.".into())
        }
    }

    pub(super) async fn directory(&mut self,home:&Path,events:&Events)->Result<()>{
        let mut message=String::new();
        loop {
            let rows=self.servers.iter().map(|(id,cfg)|json!({
                "id":id,"active":self.live.contains_key(id),"saved":cfg.disabled,
                "tools":self.live.get(id).map(|c|c.tools.len()),"error":self.errors.get(id)
            }).to_string()).collect();
            let title=if self.unlimited(){"MCP:pro"}else{"MCP:free"};
            let action=ask(events,title,message,rows,Mode::List).await?;
            if matches!(action,Choice::Cancel){return Ok(())}
            let failure_id=match &action{
                Choice::Value(id)=>Some(id.split_once(':').map_or(id.as_str(),|(_,value)|value)).filter(|id|self.servers.contains_key(*id)).map(str::to_owned),
                Choice::Toggle(i)=>self.servers.keys().nth(*i).cloned(),
                _=>None,
            };
            let result:Result<String>=async{
                match action{
                    Choice::Value(id) if id.starts_with("manual:")=>self.manual(home,events,&id[7..]).await,
                    Choice::Value(id) if id.starts_with("edit:") || id.starts_with("check:")=>{
                        let (op,id)=id.split_once(':').unwrap();
                        let mut cfg=self.servers.get(id).context("Servidor inexistente")?.clone();
                        if op=="edit"{
                            if let Ok(e)=entry(id){
                                cfg=e.config();
                            }else{
                                let source=input(events,"MCP:manual",false).await?;
                                if source.starts_with("http"){
                                    let url=reqwest::Url::parse(&source)?;
                                    ensure!(url.username().is_empty()&&url.password().is_none()&&url.query().is_none()&&url.fragment().is_none(),"URL sin credenciales");
                                }
                                cfg=install::install_mcp_from_url(&source).await?.1;
                            }
                        }else if !self.live.contains_key(id){
                            confirm(events,format!("Comprobar y activar · {id}")).await?;
                        }
                        self.activate(home,events,id.to_owned(),cfg).await
                    }
                    Choice::Value(id)=>self.connect_entry(home,events,entry(&id)?).await,
                    Choice::Add=>{
                        let source=input(events,"MCP:manual",false).await?;
                        self.manual(home,events,&source).await
                    }
                    Choice::Toggle(i)|Choice::Remove(i)=>{
                        let name=self.servers.keys().nth(i).context("Servidor inexistente")?.clone();
                        let mut updated=self.servers.clone();
                        if matches!(action,Choice::Remove(_)){
                            confirm(events,format!("Eliminar MCP · {name}")).await?;
                            updated.remove(&name);
                        }else if self.live.contains_key(&name){
                            updated.get_mut(&name).unwrap().disabled=true;
                        }else{
                            return self.activate(home,events,name.clone(),self.servers[&name].clone()).await
                        }
                        mcp::persist(home,&updated)?;
                        self.servers=updated;
                        if let Some(mut conn)=self.live.remove(&name){conn.disconnect().await}
                        self.errors.remove(&name);
                        Ok(String::new())
                    }
                    _=>Ok(String::new())
                }
            }.await;
            message=result.unwrap_or_else(|e|format!("! {e}"));
            if let Some(id)=failure_id.filter(|id|!self.live.contains_key(id)&&message.starts_with('!')){
                self.errors.insert(id,message.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_credentials_and_collector(){
        let mut cfg=entry("twilio").unwrap().config();
        assert_eq!(cfg.missing().len(),2);
        cfg.env.insert("TWILIO_AUTH_TOKEN".into(),"demo-credential".into());
        assert_eq!(cfg.missing(),["TWILIO_ACCOUNT_SID"]);
        assert!(entry("notion").unwrap().config().command.is_empty());
        assert!(entry("github").unwrap().credentials.starts_with("https://github.com/settings/"));
    }

    #[tokio::test]
    async fn manual_cancellation_leaves_no_configuration()->Result<()>{
        let mut ext=Extensions::default();
        let dir=tempfile::tempdir()?;
        let (events,mut rx)=tokio::sync::mpsc::unbounded_channel();
        let action=ext.manual(dir.path(),&events,"https://example.com/mcp");
        let cancel=async{
            let Some(HarnessEvent::Dialog(q))=rx.recv().await else{panic!("approval missing")};
            let _=q.send.send(Choice::Cancel);
        };
        let (result,())=tokio::join!(action,cancel);
        assert!(result.is_err()&&ext.servers.is_empty());
        assert!(ext.manual(dir.path(),&events,"https://example.com/mcp?token=dummy").await.is_err());
        assert!(ext.manual(dir.path(),&events,"https://alice:dummy@example.com/mcp").await.is_err());
        assert!(!dir.path().join("mcp.json").exists());
        Ok(())
    }

    #[test]
    fn catalog_has_unique_ids_sources_and_usable_transports(){
        let mut ids=BTreeSet::new();
        let mut endpoints=BTreeSet::new();
        let mut names=BTreeSet::new();
        assert!(CATALOG.len()>=250);
        for e in CATALOG.iter(){
            assert!(ids.insert(&e.id)&&names.insert(e.name.to_lowercase())&&endpoints.insert(&e.target),"duplicate {}",e.id);
            assert!(!e.id.is_empty()&&!e.description.trim().is_empty()&&!e.provider.trim().is_empty()&&!e.requirements.is_empty());
            for link in [&e.source,&e.credentials].into_iter().filter(|s|!s.is_empty()){
                let url=reqwest::Url::parse(link).unwrap();
                assert!(url.scheme()=="https"&&url.has_host()&&url.username().is_empty()&&url.password().is_none());
            }
            let cfg=e.config();
            if cfg.url.is_empty(){
                assert!(matches!(cfg.command.as_str(),"uvx"|"npx"|"docker"));
                assert!(!cfg.args.is_empty());
            }else{
                let url=reqwest::Url::parse(&cfg.url).unwrap();
                assert_eq!(url.scheme(),"https");
                assert!(!cfg.url.contains(['{','}']));
            }
        }
        assert_eq!(entry("filesystem").unwrap().config().args.last().unwrap(),"{folder}");
        assert_eq!(entry("github").unwrap().auth,"token");
        assert!(entry("not-a-real-server").is_err());
    }

    #[tokio::test]
    async fn suggest_only_once_then_continue_without_side_effects()->Result<()>{
        for (q,id) in [("Review a pull request","github"),("Consulta Supabase","supabase"),("Lee la página de Notion","notion"),("Investigate a Sentry incident","sentry")]{
            assert_eq!(candidates(q)[0].id,id);
        }
        assert!(candidates("Fix the memory usage of this local function").is_empty());
        let mut ext=Extensions::default();
        let dir=tempfile::tempdir()?;
        let (events,mut rx)=tokio::sync::mpsc::unbounded_channel();
        let ignore=async{
            let Some(HarnessEvent::Dialog(d))=rx.recv().await else{panic!("No suggestion")};
            assert_eq!(d.title,"MCP:suggest");
            assert_eq!(d.detail,"github");
            let _=d.send.send(Choice::Cancel);
        };
        let (out,())=tokio::join!(ext.suggest(dir.path(),&events,"GitHub"),ignore);
        assert!(out?.contains("Continue"));
        ext.suggest(dir.path(),&events,"GitHub").await?;
        assert!(rx.try_recv().is_err()&&ext.servers.is_empty());
        assert!(!dir.path().join("mcp.json").exists());
        Ok(())
    }

    #[test]
    fn plan_tracks_expiry_and_preserves_saved_profiles()->Result<()>{
        let mut ext=Extensions::default();
        assert!(!limited(false,2)&&limited(false,3)&&limited(false,4));
        ext.pro_until=Some(chrono::Utc::now()+chrono::Duration::days(1));
        assert!(!limited(ext.unlimited(),100));
        ext.pro_until=Some(chrono::Utc::now()-chrono::Duration::seconds(1));
        assert!(limited(ext.unlimited(),3));
        let dir=tempfile::tempdir()?;
        for i in 0..5{
            ext.servers.insert(format!("old{i}"),mcp::Server{disabled:i==4,..Default::default()});
        }
        mcp::persist(dir.path(),&ext.servers)?;
        let saved=mcp::load(dir.path())?;
        assert_eq!(saved.len(),5);
        assert_eq!(saved.values().filter(|s|!s.disabled).count(),4);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn windows_secret_roundtrip_and_env_reference()->Result<()>{
        let dir=tempfile::tempdir()?;
        let mut cfg=mcp::Server::default();
        cfg.env.insert("MCP_TOKEN".into(),"non-production-test-value".into());
        cfg.env.insert("EXAMPLE".into(),"env:USERPROFILE".into());
        mcp::persist(dir.path(),&BTreeMap::from([("fixture".into(),cfg)]))?;
        let raw=std::fs::read_to_string(dir.path().join("mcp.json"))?;
        assert!(raw.contains("dpapi:")&&!raw.contains("non-production-test-value"));
        let saved=mcp::load(dir.path())?;
        assert_eq!(saved["fixture"].env["MCP_TOKEN"],"non-production-test-value");
        assert_eq!(saved["fixture"].env["EXAMPLE"],"env:USERPROFILE");
        Ok(())
    }

    #[tokio::test]
    async fn replacement_recovers_on_failed_handshake()->Result<()>{
        let dir=tempfile::tempdir()?;
        let demo=mcp::Server{
            command:if cfg!(windows){"python"}else{"python3"}.into(),
            args:vec!["-c".into(),r#"import sys,json
for line in sys.stdin:
 msg=json.loads(line)
 if 'id' not in msg:continue
 result={'initialize':{'protocolVersion':'2025-06-18'},'tools/list':{'tools':[]}}[msg['method']]
 print(json.dumps({'id':msg['id'],'jsonrpc':'2.0','result':result}),flush=True)"#.into()],
            ..Default::default()
        };
        let mut ext=Extensions::default();
        let (events,mut rx)=tokio::sync::mpsc::unbounded_channel();
        let responder=tokio::spawn(async move{
            while let Some(ev)=rx.recv().await{
                if let HarnessEvent::Dialog(dialog)=ev{
                    let choice=if dialog.title=="MCP:replace"{Choice::Toggle(0)}else{Choice::Accept};
                    let _=dialog.send.send(choice);
                }
            }
        });
        for i in 0..3{
            ext.activate(dir.path(),&events,format!("demo{i}"),demo.clone()).await?;
        }
        let before=std::fs::read(dir.path().join("mcp.json"))?;
        let bad=mcp::Server{command:"missing-server-018.exe".into(),..Default::default()};
        assert!(ext.activate(dir.path(),&events,"fourth".into(),bad).await.is_err());
        assert_eq!(before,std::fs::read(dir.path().join("mcp.json"))?);
        assert_eq!(ext.live.len(),3);
        assert!(ext.live.contains_key("demo0"));
        ext.activate(dir.path(),&events,"fourth".into(),demo).await?;
        assert_eq!(ext.live.len(),3);
        assert!(ext.servers["demo0"].disabled&&ext.live.contains_key("fourth"));
        assert_eq!(ext.servers.len(),4);
        ext.close().await;
        responder.abort();
        Ok(())
    }
}

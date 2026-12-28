use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

// One bounded connection per worker. No database lock is held across an await.
thread_local! {
    static LAST: std::cell::RefCell<Option<(PathBuf, Connection)>> = const { std::cell::RefCell::new(None) };
}

fn with_db<T>(home: &Path, run: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
    let dir = if home.ends_with(".forge-harness") {
        home.with_file_name(".OnyxHarness")
    } else {
        home.to_owned()
    };
    let file = std::path::absolute(dir.join("memory.db"))?;
    LAST.with(|slot| {
        let mut cached = slot.borrow_mut();
        if let Some((path, db)) = cached.as_mut() {
            if path.as_path() == file.as_path() && file.is_file() { return run(db) }
        }
        let mut db = open(&file)?;
        let result = run(&mut db)?;
        *cached = Some((file, db));
        Ok(result)
    })
}

fn open(file: &Path) -> Result<Connection> {
    let dir = file.parent().expect("absolute database path");
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let db = Connection::open(file)?;
    db.busy_timeout(std::time::Duration::from_secs(3))?;
    let journal: String = db.query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))?;
    anyhow::ensure!(journal.eq_ignore_ascii_case("wal"), "SQLite: WAL unavailable");
    db.execute_batch("PRAGMA synchronous = NORMAL;")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS lessons(
        id INTEGER PRIMARY KEY, project TEXT NOT NULL, file TEXT NOT NULL,
        rule TEXT NOT NULL, UNIQUE(project,file,rule));
        CREATE INDEX IF NOT EXISTS lessons_recent ON lessons(project,id DESC,file,rule);
        DROP INDEX IF EXISTS by_project;")?;
    Ok(db)
}

fn excerpt(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    let lower = first.to_lowercase();
    if ["password", "token=", "api_key", "secret", "sk-", "bearer ", "contraseña"]
        .iter().any(|key| lower.contains(key)) {
        return "[detalle privado]".into();
    }
    first.chars().take(240).collect()
}

pub fn undo_rule(goal: Option<&str>) -> String {
    let change = goal.map(excerpt).unwrap_or_else(|| "último cambio en este módulo".into());
    format!("El usuario revirtió «{change}». Conserva la conducta anterior y consulta antes de repetir ese cambio.")
}

pub fn correction(goal: &str) -> Option<String> {
    let text = goal.trim();
    let lower = text.to_lowercase();
    let prefix = ["no,", "no ", "corrige ", "corrección:", "en vez de ", "mejor ",
        "te equivocaste", "no era ", "instead ", "don't ", "correction:"];
    if prefix.iter().any(|p| lower.starts_with(p))
        || [" en lugar de ", " en vez de ", " te pedí ", " debería "]
            .iter().any(|p| lower.contains(p)) {
        Some(format!("Corrección del usuario: {}", excerpt(text)))
    } else {
        None
    }
}

pub fn save(home: &Path, root: &Path, paths: &[PathBuf], rule: &str) -> Result<()> {
    let project = root.canonicalize()?.to_string_lossy().into_owned();
    with_db(home, |db| {
        let tx = db.transaction()?;
        for file in paths.iter().take(32) {
            tx.execute("INSERT OR REPLACE INTO lessons(project,file,rule) VALUES(?1,?2,?3)",
                params![project, file.to_string_lossy().replace('\\', "/"), rule])?;
        }
        tx.execute("DELETE FROM lessons WHERE project=?1 AND id NOT IN
            (SELECT id FROM lessons WHERE project=?1 ORDER BY id DESC LIMIT 512)", [&project])?;
        tx.commit()?;
        Ok(())
    })
}

pub fn recall(home: &Path, root: &Path, files: &[PathBuf], goal: &str) -> Result<Vec<String>> {
    let project = root.canonicalize()?.to_string_lossy().into_owned();
    with_db(home, |db| {
        let mut query = db.prepare_cached("SELECT file,rule FROM lessons WHERE project=?1 ORDER BY id DESC LIMIT 512")?;
        let mut rows = query.query([project])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let path = row.get_ref(0)?.as_str()?;
            let p = Path::new(path);
            let matches = files.iter().any(|f| f == p ||
                (p.file_stem() == f.file_stem() && p.extension() == f.extension()) ||
                (p.parent().is_some_and(|d| !d.as_os_str().is_empty())
                    && p.parent() == f.parent() && p.extension() == f.extension()));
            if matches || goal.contains(path) || p.file_name().and_then(|n| n.to_str()).is_some_and(|n| goal.contains(n)) {
                let rule = row.get_ref(1)?.as_str()?;
                if !found.iter().any(|r: &String| r == rule) {
                    found.push(rule.to_owned());
                }
                if found.len() == 5 { break; }
            }
        }
        Ok(found)
    })
}

#[test]
fn learns_across_sessions_and_separates_projects() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tempfile::tempdir()?;
    let home = tmp.path().join(".forge-harness");
    let files = [PathBuf::from("src/ui/app.rs")];
    let rule = correction("No, respeta el tema oscuro").unwrap();
    save(&home, root.path(), &files, &rule)?;
    save(&home, root.path(), &files, &undo_rule(Some("cambiar el fondo")))?;
    assert!(tmp.path().join(".OnyxHarness/memory.db").is_file());
    let similar = [PathBuf::from("src/ui/theme.rs")];
    let rules = recall(&home, root.path(), &similar, "")?;
    assert_eq!(rules.len(), 2);
    assert!(rules.contains(&rule));
    assert!(recall(&home, tmp.path(), &similar, "")?.is_empty());
    assert!(recall(&home, root.path(), &[PathBuf::from("src/git/shadow.rs")], "")?.is_empty());
    Ok(())
}

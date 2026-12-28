//! Bounded, opt-in performance tests. Fixtures and cleanup are outside timed samples.
//! Run: cargo test --release --test benchmark -- --ignored --nocapture --test-threads=1
use anyhow::Result;
use onyx_core::{
    context::repo_map::RepoMapCache,
    dispatch::admit,
    pro::{memory, swarm::Worktree},
    FuzzyPatcher, GitShadow,
};
use std::{
    fs,
    hint::black_box,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

fn report(name: &str, mut ns: Vec<u128>) {
    ns.sort_unstable();
    let q = |percent: usize| ns[(ns.len() * percent).div_ceil(100) - 1];
    println!(
        "{name}: n={} p50={} ns p95={} ns p99={} ns max={} ns",
        ns.len(),
        q(50),
        q(95),
        q(99),
        ns.last().unwrap()
    );
}

fn sample<T>(ns: &mut Vec<u128>, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = black_box(f());
    ns.push(start.elapsed().as_nanos());
    value
}

fn fixture(root: &Path) -> Result<()> {
    for i in 0..96 {
        let (ext, file) = match i % 3 {
            0 => ("rs", format!("pub fn item_{i}() -> usize {{ {i} }}\n")),
            1 => (
                "ts",
                format!("export function item_{i}() {{ return {i}; }}\n"),
            ),
            _ => ("py", format!("def item_{i}():\n    return {i}\n")),
        };
        fs::write(root.join(format!("unit{i}.{ext}")), file)?;
    }
    Ok(())
}

#[test]
#[ignore = "short release performance suite"]
fn message_dispatch() {
    let engine = Arc::new(tokio::sync::Mutex::new(()));
    let mut samples = Vec::with_capacity(10_100);
    for _ in 0..10_100 {
        let (id, guard, channel) = sample(&mut samples, || {
            admit(
                black_box(" Review this patch and verify the affected files. "),
                || engine.clone().try_lock_owned().map_err(|e| e.to_string()),
                tokio::sync::mpsc::unbounded_channel::<onyx_core::HarnessEvent>,
            )
        })
        .unwrap();
        black_box(id);
        drop((guard, channel));
    }
    samples.drain(..100);
    report(
        "Rust admission, uncontended Tokio lock and event channel",
        samples,
    );
}

#[test]
#[ignore = "short release performance suite"]
fn repo_map() -> Result<()> {
    let repo = tempfile::tempdir()?;
    fixture(repo.path())?;
    let (mut cold, mut warm) = (Vec::new(), Vec::new());
    for _ in 0..10 {
        let cache = RepoMapCache::default();
        let initial = sample(&mut cold, || cache.build(repo.path()))?;
        assert_eq!((initial.files, initial.skipped), (96, 0));
        assert!(initial.text.contains("item_1"));
        let next = sample(&mut warm, || cache.build(repo.path()))?;
        assert_eq!(initial.text, next.text);
    }
    report("RepoMap 96 files, empty symbol cache", cold);
    report("RepoMap 96 unchanged files", warm);
    Ok(())
}

#[test]
fn same_size_edit_and_delete() -> Result<()> {
    let repo = tempfile::tempdir()?;
    let target = repo.path().join("entry.rs");
    let cache = RepoMapCache::default();
    fs::write(&target, "fn alpha() {}")?;
    let stamp = target.metadata()?.modified()?;
    assert!(cache.build(repo.path())?.text.contains("alpha"));
    fs::write(&target, "fn bravo() {}")?;
    fs::File::options()
        .write(true)
        .open(&target)?
        .set_modified(stamp)?;
    let map = cache.build(repo.path())?;
    assert!(map.text.contains("bravo") && !map.text.contains("alpha"));
    fs::remove_file(target)?;
    assert_eq!(cache.build(repo.path())?.files, 0);
    Ok(())
}

#[test]
#[ignore = "short release performance suite"]
fn patch_and_checkpoint() -> Result<()> {
    let root = tempfile::tempdir()?;
    let home = tempfile::tempdir()?;
    fixture(root.path())?;
    let rel = Path::new("unit0.rs");
    let source = fs::read_to_string(root.path().join(rel))?;
    let mut start = Vec::new();
    let mut render = Vec::new();
    let mut apply = Vec::new();
    for i in 0..11 {
        let new = format!("pub fn item_0() -> usize {{ {} }}", i + 1);
        let patch = format!(
            "<<<<<<< SEARCH\n{}=======\n{new}\n>>>>>>> REPLACE\n",
            source
        );
        let mut shadow = sample(&mut start, || GitShadow::begin(root.path(), home.path()))?;
        let expected = sample(&mut render, || {
            FuzzyPatcher::render_patch(rel, &source, &patch)
        })?;
        sample(&mut apply, || {
            FuzzyPatcher::apply_patch(root.path(), &mut shadow, rel, &patch)
        })?;
        assert_eq!(fs::read_to_string(root.path().join(rel))?, expected);
        assert!(shadow.checkpoint().is_some());
        assert_eq!(shadow.undo()?, 1);
        assert_eq!(fs::read_to_string(root.path().join(rel))?, source);
    }
    println!("Initial shadow snapshot: {} ns", start.remove(0));
    report("Git shadow begin: 96 files, existing objects", start);
    report("Patch rendering only", render);
    report("Apply patch including shadow write", apply);
    Ok(())
}

#[test]
#[ignore = "short release performance suite"]
fn memory_lookup() -> Result<()> {
    let home = tempfile::tempdir()?;
    let project = tempfile::tempdir()?;
    let files = [PathBuf::from("src/index.rs")];
    let mut hit = Vec::new();
    let mut miss = Vec::new();
    for n in 0..512 {
        memory::save(home.path(), project.path(), &files, &format!("rule {n}"))?;
    }
    let absent = [PathBuf::from("other/main.py")];
    for i in 0..310 {
        let rules = sample(&mut hit, || {
            memory::recall(home.path(), project.path(), &files, "")
        })?;
        assert_eq!(rules.len(), 5);
        assert_eq!(rules[0], "rule 511");
        let empty = sample(&mut miss, || {
            memory::recall(home.path(), project.path(), &absent, "")
        })?;
        assert!(empty.is_empty());
        if i == 9 {
            hit.clear();
            miss.clear();
        }
    }
    report("Pro memory: 5 matches from 512", hit);
    report("Pro memory: no match, 512 candidates", miss);
    Ok(())
}

#[test]
#[ignore = "uses local git worktree in a disposable repository"]
fn parallel_worktrees() -> Result<()> {
    let repo = tempfile::tempdir()?;
    fixture(repo.path())?;
    let git = git2::Repository::init(repo.path())?;
    let sig = git2::Signature::now("Onyx bench", "bench@example.invalid")?;
    let mut index = git.index()?;
    index.add_path(Path::new("unit0.rs"))?;
    let oid = index.write_tree()?;
    fs::write(repo.path().join("unit0.rs"), "fn uncommitted() {}")?;
    git.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "fixture",
        &git.find_tree(oid)?,
        &[],
    )?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    for n in [2, 3] {
        let mut samples = vec![];
        for _ in 0..5 {
            let group = sample(&mut samples, || {
                runtime.block_on(Worktree::prepare(repo.path(), n))
            })?;
            assert_eq!(group.len(), n);
            drop(group);
            assert_eq!(git.worktrees()?.len(), 0);
            assert_eq!(
                fs::read_to_string(repo.path().join("unit0.rs"))?,
                "fn uncommitted() {}"
            );
        }
        report(
            &format!("Swarm: {n} linked worktrees and private copies"),
            samples,
        );
    }
    Ok(())
}

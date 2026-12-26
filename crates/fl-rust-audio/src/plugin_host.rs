//! Plugin discovery metadata; loading and ABI adapters are intentionally separate.
use std::path::{Path,PathBuf};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Format { Vst3, Clap }
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Candidate {pub path:PathBuf,pub format:Format}
pub fn classify(path:&Path)->Option<Format>{
 let ext=path.extension()?.to_str()?;
 if ext.eq_ignore_ascii_case("vst3"){Some(Format::Vst3)}else if ext.eq_ignore_ascii_case("clap"){Some(Format::Clap)}else{None}
}
/// Bounded discovery without executing third-party binaries or following symlinks.
pub fn discover(roots:&[PathBuf])->Vec<Candidate>{
 let mut stack:Vec<_>=roots.iter().take(128).cloned().map(|p|(p,0usize)).collect();
 let mut out=Vec::new();let mut visited=0;
 while let Some((path,depth))=stack.pop(){
  visited+=1;if visited>100000||out.len()>=4096{break;}
  let Ok(meta)=std::fs::symlink_metadata(&path)else{continue;};
  if meta.file_type().is_symlink(){continue;}
  if let Some(format)=classify(&path){out.push(Candidate{path,format});continue;}
  if meta.is_dir()&&depth<12{if let Ok(entries)=std::fs::read_dir(path){for e in entries.take(8192).flatten(){if stack.len()>=16384{break;}stack.push((e.path(),depth+1));}}}
 }
 out.sort_by(|a,b|a.path.cmp(&b.path));out.dedup_by(|a,b|a.path==b.path);out
}
#[test]fn formats(){assert_eq!(classify(Path::new("Synth.VST3")),Some(Format::Vst3));assert_eq!(classify(Path::new("Synth.clap")),Some(Format::Clap));assert_eq!(classify(Path::new("Synth.dll")),None);}

#[cfg(windows)]
pub mod clap;

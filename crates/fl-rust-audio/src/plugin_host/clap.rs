//! Windows CLAP entry and factory discovery. Explicit loading of trusted plugins only.
use std::{ffi::{c_char,c_void,CStr,CString},path::Path,os::windows::ffi::OsStrExt,ptr::NonNull};
#[link(name="kernel32")]
unsafe extern "system" {
 fn LoadLibraryExW(path:*const u16,file:*mut c_void,flags:u32)->*mut c_void;
 fn GetProcAddress(module:*mut c_void,name:*const c_char)->*mut c_void;
 fn FreeLibrary(module:*mut c_void)->i32;
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct Version{pub major:u32,pub minor:u32,pub revision:u32}
#[repr(C)]
struct Entry{version:Version,init:Option<unsafe extern "C" fn(*const c_char)->bool>,deinit:Option<unsafe extern "C" fn()>,factory:Option<unsafe extern "C" fn(*const c_char)->*const c_void>}
#[repr(C)]
struct Descriptor{version:Version,id:*const c_char,name:*const c_char,vendor:*const c_char,url:*const c_char,manual:*const c_char,support:*const c_char,version_text:*const c_char,description:*const c_char,features:*const *const c_char}
#[repr(C)]
struct Factory{count:Option<unsafe extern "C" fn(*const Factory)->u32>,descriptor:Option<unsafe extern "C" fn(*const Factory,u32)->*const Descriptor>,create:Option<unsafe extern "C" fn(*const Factory,*const c_void,*const c_char)->*const c_void>}
struct Library(NonNull<c_void>);
impl Drop for Library{fn drop(&mut self){unsafe{FreeLibrary(self.0.as_ptr());}}}
pub struct Module{entry:NonNull<Entry>,factory:NonNull<Factory>,_library:Library}
#[derive(Debug,Clone)]
pub struct PluginInfo{pub id:String,pub name:String}
impl Module{
 /// # Safety
 /// The caller must trust the binary: native plugins execute arbitrary code in this process.
 pub unsafe fn open(path:&Path)->Result<Self,String>{
  let path=path.canonicalize().map_err(|e|e.to_string())?;
  if !path.is_file()||super::classify(&path)!=Some(super::Format::Clap){return Err("Expected CLAP file".into());}
  let utf8=CString::new(path.to_str().ok_or("Non UTF-8 path")?).map_err(|_|"Invalid path")?;
  let wide:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
  let library=Library(NonNull::new(unsafe{LoadLibraryExW(wide.as_ptr(),std::ptr::null_mut(),0x1100)}).ok_or("Cannot load CLAP library")?);
  let entry=NonNull::new(unsafe{GetProcAddress(library.0.as_ptr(),c"clap_entry".as_ptr())}.cast::<Entry>()).ok_or("Missing clap_entry")?;
  let e=unsafe{entry.as_ref()};
  if e.version.major!=1{return Err("Unsupported CLAP ABI".into());}
  let init=e.init.ok_or("Missing init")?;let deinit=e.deinit.ok_or("Missing deinit")?;let factory=e.factory.ok_or("Missing get_factory")?;
  if !unsafe{init(utf8.as_ptr())}{return Err("CLAP initialization failed".into());}
  let Some(factory)=NonNull::new(unsafe{factory(c"clap.plugin-factory".as_ptr())}.cast_mut().cast::<Factory>())else{unsafe{deinit()};return Err("Missing plugin factory".into());};
  Ok(Self{entry,factory,_library:library})
 }
 pub fn plugins(&self)->Vec<PluginInfo>{
  let f=unsafe{self.factory.as_ref()};let (Some(count),Some(descriptor))=(f.count,f.descriptor)else{return vec![];};
  let mut out=Vec::new();
  for i in 0..unsafe{count(self.factory.as_ptr())}.min(4096){
   let Some(d)=(unsafe{descriptor(self.factory.as_ptr(),i).as_ref()})else{continue;};
   if d.version.major!=1||d.id.is_null()||d.name.is_null(){continue;}
   let id=unsafe{CStr::from_ptr(d.id)}.to_string_lossy().into_owned();
   let name=unsafe{CStr::from_ptr(d.name)}.to_string_lossy().into_owned();
   if !id.is_empty()&&!out.iter().any(|p:&PluginInfo|p.id==id){out.push(PluginInfo{id,name});}
  }out
 }
}
impl Drop for Module{fn drop(&mut self){if let Some(f)=unsafe{self.entry.as_ref()}.deinit{unsafe{f()};}}}

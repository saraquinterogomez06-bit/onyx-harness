//! Windows DPAPI binds each stored credential to the current Windows account.
use anyhow::Result;

#[cfg(windows)]
fn transform(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CryptProtectData,CryptUnprotectData,CRYPT_INTEGER_BLOB},
    };
    use std::ptr::{null,null_mut};
    let input=CRYPT_INTEGER_BLOB{cbData:data.len().try_into()?,pbData:data.as_ptr().cast_mut()};
    let mut output=CRYPT_INTEGER_BLOB{cbData:0,pbData:null_mut()};
    // DPAPI owns the output until LocalFree. Never allow an OS prompt on a worker.
    unsafe {
        let ok=if protect {
            CryptProtectData(&input,null(),null(),null_mut(),null(),1,&mut output)
        }else{
            CryptUnprotectData(&input,null_mut(),null(),null_mut(),null(),1,&mut output)
        };
        anyhow::ensure!(ok!=0,"Windows no pudo acceder a la credencial");
        let bytes=std::slice::from_raw_parts(output.pbData,output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}

pub fn seal(value:&str)->Result<String>{
    if value.starts_with("env:") || value.is_empty(){return Ok(value.into())}
    #[cfg(windows)]
    return Ok(format!("dpapi:{}",hex::encode(transform(value.as_bytes(),true)?)));
    #[cfg(not(windows))]
    anyhow::bail!("Define la credencial con env:VARIABLE en este sistema")
}

pub fn reveal(value:&str)->Result<String>{
    #[cfg(windows)]
    if let Some(data)=value.strip_prefix("dpapi:"){
        return Ok(String::from_utf8(transform(&hex::decode(data)?,false)?)?)
    }
    Ok(value.into())
}

use super::{Update, image::DecodedImage};
use std::sync::mpsc::{self,Sender};
use std::fs;

// One fixed-size RGB565 preview per slot. Even interrupted writes cannot
// expand the cache beyond 80 * (64800 + 1024 + 8) bytes.
const SLOTS: usize = 80;
const W: usize = 240;
const H: usize = 135;
fn path(slot:usize)->String {format!("/data/daypress.p{slot:02}")}
pub fn key(url:&str)->&str {
    url.split(['?', '#']).next().unwrap_or(url).trim_end_matches('/')
}
fn unpack(bytes:&[u8])->Option<(u64,String,DecodedImage)> {
    if !(9+W*H*2..=1032+W*H*2).contains(&bytes.len()){return None}
    let age=u64::from_le_bytes(bytes[..8].try_into().ok()?);
    let cut=bytes.len()-W*H*2;
    let url=std::str::from_utf8(&bytes[8..cut]).ok()?;
    if !url.starts_with("https://"){return None}
    let pixels=bytes[cut..].chunks_exact(2).map(|p|{
        let v=u16::from_le_bytes([p[0],p[1]]) as u32;
        0xff000000 | ((v>>11)*255/31)<<16 | (((v>>5)&63)*255/63)<<8 | (v&31)*255/31
    }).collect();
    Some((age,url.to_owned(),DecodedImage{width:W as u32,height:H as u32,pixels}))
}
pub fn start(tx:Sender<Update>)->Sender<(String,DecodedImage)> {
    let (save,rx)=mpsc::channel::<(String,DecodedImage)>();
    std::thread::spawn(move||{
        let mut index=vec![(0u64,String::new());SLOTS];
        let mut age=0;
        for (slot,entry) in index.iter_mut().enumerate(){
            if let Some((n,url,img))=fs::read(path(slot)).ok().and_then(|v|unpack(&v)){
                age=age.max(n);
                *entry=(n,url.clone());
                let _=tx.send(Update::Thumb(url,img,true));
            }
        }
        let _=tx.send(Update::Ready);
        for (url,img) in rx {
            if url.len()>1024 {continue}
            let slot=index.iter().position(|e|e.1==url)
                .unwrap_or_else(||index.iter().enumerate().min_by_key(|(_,e)|e.0).unwrap().0);
            age=age.saturating_add(1);
            let mut data=Vec::with_capacity(8+url.len()+W*H*2);
            data.extend(age.to_le_bytes());
            data.extend(url.as_bytes());
            let (w,h)=(img.width as usize,img.height as usize);
            let (cw,ch)=(w.min(h*W/H),h.min(w*H/W));
            for y in 0..H {
                let row=((h-ch)/2+y*ch/H)*w;
                for x in 0..W {
                    let p=img.pixels[row+(w-cw)/2+x*cw/W];
                    let v=((p>>8)&0xf800)|((p>>5)&0x7e0)|((p>>3)&31);
                    data.extend((v as u16).to_le_bytes());
                }
            }
            if let Some((_,_,preview))=unpack(&data){
                let _=tx.send(Update::Thumb(url.clone(),preview,false));
            }
            if fs::write(path(slot),data).is_ok(){index[slot]=(age,url);}
        }
    });
    save
}

// Native, bounded, offline renderer. Only Studio links image decoding/font rasterisation.
use crate::decks::Result;
use crate::editor::{Deck,Button};
use image::{Rgba,RgbaImage,imageops::FilterType};
use std::{io::Cursor,path::Path};
const W:u32=480;
const H:u32=232;
fn decode(path:&str)->Result<RgbaImage>{
    let p=Path::new(path);
    // Local absolute files only; no network shares, device paths or URL fetches.
    let b=path.as_bytes();
    if b.len()<3||!b[0].is_ascii_alphabetic()||b[1]!=b':'||b[2]!=b'\\'||path[2..].contains(':')||path[3..].split('\\').any(|p|p.is_empty()||p.ends_with('.')||p.ends_with(' ')){return Err("Artwork needs an absolute local Windows file path".into())}
    let data=crate::decks::read_limited(p,32*1024*1024)?;
    let r=image::ImageReader::new(Cursor::new(&data)).with_guessed_format().map_err(|e|e.to_string())?;
    let (w,h)=r.into_dimensions().map_err(|e|e.to_string())?;
    if w==0||h==0||w>8192||h>8192||w as u64*h as u64>16_777_216{return Err("Artwork exceeds 16 megapixels / 8192 pixels per dimension".into())}
    image::load_from_memory(&data).map(|i|i.to_rgba8()).map_err(|e|e.to_string())
}
fn rgb(s:&str)->Result<Rgba<u8>>{
    if s.len()!=7||!s.starts_with('#')||!s[1..].bytes().all(|c|c.is_ascii_hexdigit()){return Err("Background colour must be #RRGGBB".into())}
    let n=u32::from_str_radix(&s[1..],16).map_err(|e|e.to_string())?;
    Ok(Rgba([(n>>16) as u8,(n>>8) as u8,n as u8,255]))
}
fn blend(canvas:&mut RgbaImage,x:i32,y:i32,c:Rgba<u8>){
    if x<0||y<0||x>=canvas.width() as i32||y>=canvas.height() as i32{return}
    let dst=canvas.get_pixel_mut(x as u32,y as u32);
    let a=c[3] as u32;
    for i in 0..3{dst[i]=((c[i] as u32*a+dst[i] as u32*(255-a)+127)/255) as u8;}dst[3]=255;
}
fn fit(canvas:&mut RgbaImage,i:&RgbaImage,x:i32,y:i32,w:u32,h:u32){
    if w==0||h==0{return}
    let scale=(w as f64/i.width() as f64).min(h as f64/i.height() as f64);
    let ww=((i.width() as f64*scale).round() as u32).clamp(1,w);
    let hh=((i.height() as f64*scale).round() as u32).clamp(1,h);
    let im=image::imageops::resize(i,ww,hh,FilterType::Lanczos3);
    for (xx,yy,p) in im.enumerate_pixels(){blend(canvas,x+((w-ww)/2+xx) as i32,y+((h-hh)/2+yy) as i32,*p);}
}
fn rounded(x:i32,y:i32,w:i32,h:i32,r:i32)->bool{
    if x<0||y<0||x>=w||y>=h{return false}
    let dx=x-x.clamp(r,w-1-r);let dy=y-y.clamp(r,h-1-r);dx*dx+dy*dy<=r*r
}
// Explicit line breaks from imported Stream Deck profiles are layout data.
// Ignore other non-printable characters for artwork only; keep original
// caption bytes intact in the deck model.
fn caption_lines(label:&str)->Vec<String>{
    label.replace("\r\n","\n").replace('\r',"\n").split('\n').map(|line|
        line.chars().filter_map(|c|if c=='\t'{Some(' ')}else if c.is_control(){None}else{Some(c)}).collect()
    ).collect()
}
fn label_reserve(b:&Button)->i32{
    if b.label.trim().is_empty(){return 0}
    let count=caption_lines(&b.label).len().min(4) as i32;
    let step=((b.height as f32/7.).clamp(10.,17.)*1.20).ceil() as i32;
    (20.max(count*step+4)).min((b.height/2).max(1))
}
fn label(canvas:&mut RgbaImage,b:&Button,font:&fontdue::Font){
    if b.label.trim().is_empty(){return}
    let size=(b.height as f32/7.).clamp(10.,17.);
    let max_w=(b.width-6).max(1) as f32;
    let step=(size*1.20).ceil() as i32;
    let region_h=if b.image_path.is_empty(){b.height}else{label_reserve(b)};
    let region_y=b.y+b.height-region_h;
    let lines=caption_lines(&b.label);
    let count=lines.len().min((region_h/step).max(1) as usize);
    let centre=region_y+region_h/2;
    for (i,line) in lines.iter().take(count).enumerate(){
        let mut glyphs=Vec::new();let mut total=0.;
        for ch in line.chars(){
            let (m,bitmap)=font.rasterize(ch,size);
            if total+m.advance_width>max_w{break}
            total+=m.advance_width;glyphs.push((m,bitmap));
        }
        let mut x=b.x as f32+(b.width as f32-total)/2.;
        let cy=centre+((2*i as i32-count as i32+1)*step)/2;
        let baseline=cy+(size*0.35).round() as i32;
        for (m,bitmap) in glyphs{
            let xx=x.round() as i32+m.xmin;
            let yy=baseline-m.height as i32-m.ymin;
            for row in 0..m.height{for col in 0..m.width{
                let a=bitmap[row*m.width+col];let px=xx+col as i32;let py=yy+row as i32;
                if px>=b.x&&px<b.x+b.width&&py>=region_y&&py<b.y+b.height{
                    if px+1<b.x+b.width&&py+1<b.y+b.height{blend(canvas,px+1,py+1,Rgba([0,0,0,a/2]));}
                    blend(canvas,px,py,Rgba([255,255,255,a]));
                }
            }}x+=m.advance_width;
        }
    }
}
pub fn render(d:&Deck)->Result<RgbaImage>{
    d.validate()?;
    let mut out=RgbaImage::from_pixel(W,H,rgb(&d.background_color)?);
    if !d.background_path.is_empty(){
        let i=decode(&d.background_path)?;
        // Bounded crop before scaling, rather than resizing huge aspect ratios.
        let (w,h)=i.dimensions();let (cw,ch)=if w as u64*H as u64>h as u64*W as u64{((h as u64*W as u64/H as u64).max(1) as u32,h)}else{(w,(w as u64*H as u64/W as u64).max(1) as u32)};
        let crop=image::imageops::crop_imm(&i,(w-cw)/2,(h-ch)/2,cw,ch).to_image();
        let scaled=image::imageops::resize(&crop,W,H,FilterType::Lanczos3);
        for (x,y,p) in scaled.enumerate_pixels(){blend(&mut out,x as i32,y as i32,*p);}
    }
    let font_path=std::path::PathBuf::from(std::env::var_os("WINDIR").ok_or("WINDIR unavailable")?).join("Fonts").join("segoeuib.ttf");
    let font=fontdue::Font::from_bytes(crate::decks::read_limited(&font_path,16*1024*1024)?,fontdue::FontSettings::default()).map_err(|e|e.to_string())?;
    let colors=[[54,84,136],[47,102,122],[103,69,136],[107,74,102],[60,113,94],[109,86,76]];
    for (n,b) in d.buttons.as_deref().unwrap_or(&[]).iter().enumerate(){
        let r=6.min(b.width.min(b.height)/4);
        if b.style!="image"{for y in 0..b.height{for x in 0..b.width{
            if rounded(x,y,b.width,b.height,r){
                let c=if rounded(x-2,y-2,b.width-4,b.height-4,(r-2).max(0)){colors[n%6]}else{[170,225,245]};
                blend(&mut out,b.x+x,b.y+y,Rgba([c[0],c[1],c[2],255]));
            }
        }}}
        if !b.image_path.is_empty(){let i=decode(&b.image_path)?;let inset=if b.style=="image"{0}else{6.max(b.width.min(b.height)/12)};
            fit(&mut out,&i,b.x+inset,b.y+inset,(b.width-2*inset).max(1) as u32,(b.height-2*inset-label_reserve(b)).max(1) as u32);
        }
        label(&mut out,b,&font);
    }
    Ok(out)
}
pub fn navigation_icon(path:Option<&str>,default_bytes:&[u8])->Result<Vec<u8>>{
    let im=match path{Some(p)=>decode(p)?,None=>image::load_from_memory_with_format(default_bytes,image::ImageFormat::Png).map_err(|e|e.to_string())?.to_rgba8()};
    let mut out=RgbaImage::from_pixel(24,24,Rgba([46,52,80,255]));
    fit(&mut out,&im,0,0,24,24);Ok(rgb565(&out))
}
pub fn rgb565(i:&RgbaImage)->Vec<u8>{
    let mut b=Vec::with_capacity(i.width() as usize*i.height() as usize*2);
    for p in i.pixels(){let v=((p[0] as u16>>3)<<11)|((p[1] as u16>>2)<<5)|(p[2] as u16>>3);b.extend_from_slice(&v.to_le_bytes());}b
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn imported_caption_lines(){assert_eq!(caption_lines("Hello\r\nworld\t!\u{0001}"),vec!["Hello".to_string(),"world !".to_string()]);}
 #[test]fn wire_colors(){let im=RgbaImage::from_pixel(1,1,Rgba([255,0,0,255]));assert_eq!(rgb565(&im),[0,248]);}
 #[test]fn alpha(){let mut im=RgbaImage::from_pixel(1,1,Rgba([0,0,0,255]));blend(&mut im,0,0,Rgba([255,255,255,128]));assert_eq!(im.get_pixel(0,0).0,[128,128,128,255]);}
}

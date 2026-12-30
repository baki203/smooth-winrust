use super::*;

unsafe fn label(dc:HDC,mut r:RECT,font:HFONT,value:&str,color:u32,align:u32) {
    let old=SelectObject(dc,font);
    SetTextColor(dc,color);
    SetBkMode(dc,TRANSPARENT as i32);
    let mut b=w(value);
    DrawTextW(dc,b.as_mut_ptr(),-1,&mut r,align|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
    SelectObject(dc,old);
}

pub(super) unsafe fn draw(v:&View,item:&DRAWITEMSTRUCT) {
    let (dc,mut r,id)=(item.hDC,item.rcItem,item.CtlID as i32);
    let selected=item.itemState & ODS_SELECTED!=0;
    let p=pal();
    let place=(id>=PLACE).then(||(id-PLACE) as usize);
    let bg=if id==IDOK { p.accent } else if selected || place.is_some() && place==v.place.get() { p.active } else { p.hover };
    let old=SetDCBrushColor(dc,bg);
    FillRect(dc,&r,GetStockObject(DC_BRUSH) as _);
    SetDCBrushColor(dc,old);
    if item.itemState & ODS_FOCUS!=0 { DrawFocusRect(dc,&r); }
    let mut align=DT_CENTER;
    if let Some(place)=place {
        r.left+=v.px(10);
        let icon=v.places.get(place).map_or("",|p|p.glyph);
        label(dc,r,v.glyphs,icon,p.accent,DT_LEFT);
        r.left+=v.px(27);
        align=DT_LEFT;
    }
    let color=if item.itemState & ODS_DISABLED!=0 { p.dim } else if id==IDOK { 0xffffff } else { p.text };
    label(dc,r,v.font,&text(item.hwndItem),color,align);
}

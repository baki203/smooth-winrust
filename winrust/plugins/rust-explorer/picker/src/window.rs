#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

pub(crate) unsafe fn text(h: HWND) -> String {
    let mut b = vec![0u16; (GetWindowTextLengthW(h)+1).clamp(1,32768) as usize];
    let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n as usize])
}

pub(crate) unsafe extern "system" fn wnd(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *const View;
    if state.is_null() { return DefWindowProcW(h,msg,wp,lp); }
    let v = &*state;
    match msg {
        WM_NCDESTROY => { SetWindowLongPtrW(h, GWLP_USERDATA, 0); }
        WM_CLOSE => { PostMessageW(h, ACTION, IDCANCEL as _, 0); return 0; }
        WM_COMMAND => { PostMessageW(h, ACTION, wp, 0); return 0; }
        winrust_common::fg::WM_FORCE => { winrust_common::fg::take_foreground(h); return 0; }
        WM_SIZE if wp != SIZE_MINIMIZED as usize => { layout(h, v); return 0; }
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            GetClientRect(h,&mut r);
            FillRect(wp as _, &r,v.surface);
            return 1;
        }
        WM_PAINT if winrust_common::glass::frame::top(h)!=0 => { glass::paint(h,v); return 0; }
        WM_CTLCOLOREDIT if winrust_common::glass::frame::top(h)!=0 => return glass::field(wp as _) as _,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            SetTextColor(wp as _, if GetDlgCtrlID(lp as _) == STATUS { pal().dim } else { pal().text });
            SetBkColor(wp as _, pal().bg);
            return v.surface as _;
        }
        WM_DRAWITEM if lp != 0 && winrust_common::glass::frame::top(h)!=0 => { glass::item(v, &*(lp as *const DRAWITEMSTRUCT)); return 1; }
        WM_DRAWITEM if lp != 0 => { paint::draw(v, &*(lp as *const DRAWITEMSTRUCT)); return 1; }
        WM_GETMINMAXINFO if lp != 0 => {
            (* (lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x:v.px(if v.mode==Mode::Open { 640 } else { 720 }), y:v.px(420) };
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h,msg,wp,lp)
}

pub(crate) unsafe fn layout(h: HWND,v: &View) {
    if glass::layout(h,v) { return; }
    let mut r = RECT::default();
    GetClientRect(h,&mut r);
    let (width,height)=(r.right*96/v.dpi,r.bottom*96/v.dpi);
    let place = |id,x,y,w,hgt| {
        let c = GetDlgItem(h,id);
        if !c.is_null() { MoveWindow(c,v.px(x),v.px(y),v.px(w),v.px(hgt),1); }
    };
    place(BACK,12,12,34,32);
    place(UP,50,12,34,32);
    place(LOCATION,94,12,width-306,32);
    place(QUERY,width-202,12,190,32);
    for i in 0..5 { place(PLACE+i,12,58+i*39,142,34); }
    let naming=if shown(h,NEWNAME) { 36 } else { 0 };
    place(NEWNAME,164,56,width-176,28);
    place(LIST,164,56+naming,width-176,height-153-naming);
    place(STATUS,14,height-91,width-28,19);
    place(NAME,14,height-67,if v.mode==Mode::Folder { width-26 } else { width-245 },28);
    place(TYPES,width-220,height-67,208,240);
    place(NATIVE,12,height-35,168,29);
    place(NEW,188,height-35,130,29);
    let more=if v.mode==Mode::Folder { 52 } else { 0 };
    place(IDOK,width-220-more,height-35,98+more,29);
    place(IDCANCEL,width-114,height-35,102,29);
}

/// Wants to be seen, whether or not the dialog itself is on the screen yet.
pub(crate) unsafe fn shown(h: HWND,id: i32) -> bool {
    let c=GetDlgItem(h,id);
    !c.is_null() && GetWindowLongW(c,GWL_STYLE) as u32 & WS_VISIBLE!=0
}

pub(crate) unsafe fn controls(h: HWND,v:&View, ask:&Ask) -> bool {
    let mut ok = true;
    let mut add = |id,class:&str,label:&str,flags:u32| {
        let c=CreateWindowExW(0,w(class).as_ptr(),w(label).as_ptr(),WS_CHILD|WS_VISIBLE|flags,0,0,1,1,h,id as usize as _,GetModuleHandleW(null()),null());
        if c.is_null() { ok=false; } else { SendMessageW(c,WM_SETFONT,v.font as _,0); }
        c
    };
    let button = WS_TABSTOP | BS_OWNERDRAW as u32;
    add(BACK,"BUTTON","←",button);
    add(UP,"BUTTON","↑",button);
    let border = if winrust_common::style::frosted() { 0 } else { WS_BORDER };
    let edit = WS_TABSTOP|border|ES_AUTOHSCROLL as u32;
    let search=t!("Поиск","Search",ja:"検索",pt:"Pesquisar",zh:"搜索", es: "Buscar", de: "Suchen",tw:"搜尋", uk: "Пошук");
    let filename=t!("Имя файла","File name",ja:"ファイル名",pt:"Nome do arquivo",zh:"文件名", es: "Nombre de archivo", de: "Dateiname",tw:"檔案名稱", uk: "Ім'я файлу");
    add(LOCATION,"EDIT","",edit);
    let query = add(QUERY,"EDIT","",edit);
    SendMessageW(query,EM_SETCUEBANNER,1,w(search).as_ptr() as _);
    for (i,label) in [
        t!("Главная","Home",ja:"ホーム",pt:"Início",zh:"主页", es: "Inicio", de: "Start",tw:"首頁", uk: "Головна"),
        t!("Рабочий стол","Desktop",ja:"デスクトップ",pt:"Área de trabalho",zh:"桌面", es: "Escritorio",tw:"桌面", uk: "Робочий стіл"),
        t!("Загрузки","Downloads",ja:"ダウンロード",pt:"Downloads",zh:"下载", es: "Descargas",tw:"下載", uk: "Завантаження"),
        t!("Документы","Documents",ja:"ドキュメント",pt:"Documentos",zh:"文档", es: "Documentos", de: "Dokumente",tw:"文件", uk: "Документи"),
        t!("Изображения","Pictures",ja:"画像",pt:"Imagens",zh:"图片", es: "Imágenes", de: "Bilder",tw:"圖片", uk: "Зображення"),
    ].into_iter().enumerate() { add(PLACE+i as i32,"BUTTON",label,button); }
    let list=add(LIST,"LISTBOX","",WS_TABSTOP|WS_VSCROLL|border|(LBS_NODATA|LBS_OWNERDRAWFIXED|LBS_NOINTEGRALHEIGHT|LBS_NOTIFY | if v.many { LBS_EXTENDEDSEL } else { 0 }) as u32);
    SendMessageW(list,LB_SETITEMHEIGHT,0,v.px(30) as _);
    add(STATUS,"STATIC","",0);
    if v.mode!=Mode::Open {
        let c=add(NEWNAME,"EDIT","",edit);
        ShowWindow(c,SW_HIDE);
    }
    let name=add(NAME,"EDIT",&ask.name,edit);
    let folder=t!("Папка","Folder",ja:"フォルダー",pt:"Pasta",zh:"文件夹", es: "Carpeta", de: "Ordner",tw:"資料夾", uk: "Папка");
    SendMessageW(name,EM_SETCUEBANNER,1,w(if v.mode==Mode::Folder { folder } else { filename }).as_ptr() as _);
    if v.mode!=Mode::Folder {
        let types=add(TYPES,"COMBOBOX","",WS_VSCROLL|WS_TABSTOP|CBS_DROPDOWNLIST as u32);
        for (label,_) in &ask.types { SendMessageW(types,CB_ADDSTRING,0,w(label).as_ptr() as _); }
        SendMessageW(types,CB_SETCURSEL,ask.kind,0);
    }
    add(IDOK,"BUTTON",match v.mode {
        Mode::Open=>t!("Открыть","Open",ja:"開く",pt:"Abrir",zh:"打开", es: "Abrir", de: "Öffnen",tw:"開啟", uk: "Відкрити"),
        Mode::Save=>t!("Сохранить","Save",ja:"保存",pt:"Salvar",zh:"保存", es: "Guardar", de: "Speichern",tw:"儲存", uk: "Зберегти"),
        Mode::Folder=>t!("Выбрать папку","Select folder",ja:"フォルダーの選択",pt:"Selecionar pasta",zh:"选择文件夹", es: "Elegir carpeta", de: "Ordner auswählen",tw:"選取資料夾", uk: "Вибрати папку"),
    },button);
    add(IDCANCEL,"BUTTON",t!("Отмена","Cancel",ja:"キャンセル",pt:"Cancelar",zh:"取消", es: "Cancelar", de: "Abbrechen",tw:"取消", uk: "Скасувати"),button);
    add(NATIVE,"BUTTON",t!("Диалог Windows","Windows dialog",ja:"Windows ダイアログ",pt:"Diálogo do Windows",zh:"Windows 对话框", es: "Diálogo de Windows", de: "Windows-Dialog",tw:"Windows 對話方塊", uk: "Діалог Windows"),button);
    if v.mode!=Mode::Open { add(NEW,"BUTTON",new_folder(),button); }
    for id in [NAME,QUERY,LOCATION,NEWNAME] {
        SendDlgItemMessageW(h,id,EM_SETMARGINS,(EC_LEFTMARGIN|EC_RIGHTMARGIN) as usize,(v.px(7)*0x10001) as _);
    }
    if !style().light() {
        for id in [LIST, TYPES] { SetWindowTheme(GetDlgItem(h,id),windows_sys::core::w!("DarkMode_Explorer"),null()); }
    }
    glass::controls(h,v);
    layout(h,v);
    ok
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\"))
}

pub(crate) fn place(index: i32) -> PathBuf {
    use windows_sys::Win32::UI::Shell::*;
    let id = match index { 1=>FOLDERID_Desktop,2=>FOLDERID_Downloads,3=>FOLDERID_Documents,4=>FOLDERID_Pictures,_=>return home() };
    known_folder(&id).unwrap_or_else(home)
}

pub(crate) fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use windows_sys::Win32::{System::Com::CoTaskMemFree,UI::Shell::*};
    unsafe {
        let mut ptr=null_mut();
        if SHGetKnownFolderPath(id,KF_FLAG_DONT_VERIFY as u32,null_mut(),&mut ptr)<0 || ptr.is_null() { return None; }
        let mut len=0;
        while *ptr.add(len)!=0 { len+=1; }
        let path=PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(ptr,len)));
        CoTaskMemFree(ptr as _);
        Some(path)
    }
}

pub(crate) fn new_folder() -> &'static str {
    t!("Новая папка","New folder",ja:"新しいフォルダー",pt:"Nova pasta",zh:"新建文件夹", es: "Nueva carpeta", de: "Neuer Ordner",tw:"新增資料夾", uk: "Нова папка")
}

pub(crate) unsafe fn refresh(h: HWND,v:&View,types:&[(String,String)]) {
    let query=text(GetDlgItem(h,QUERY)).to_lowercase();
    let index=SendDlgItemMessageW(h,TYPES,CB_GETCURSEL,0,0) as usize;
    let mask=types.get(index).map_or("*.*",|pair|&pair.1);
    let mut visible=v.visible.borrow_mut();
    visible.clear();
    for (i,row) in v.rows.borrow().iter().enumerate() {
        if (row.dir || v.mode!=Mode::Folder && listing::matches(&row.name,mask)) && (query.is_empty() || row.name.to_lowercase().contains(&query)) { visible.push(i); }
    }
    let count=visible.len();
    drop(visible);
    let list=GetDlgItem(h,LIST);
    if !v.many { SendMessageW(list,LB_SETCURSEL,usize::MAX,0); }
    SendMessageW(list,LB_SETCOUNT,count,0);
    InvalidateRect(list,null(),1);
    SetDlgItemTextW(h,STATUS,w(&format!("{}  ·  {count}",t!("Элементы","Items",ja:"項目",pt:"Itens",zh:"项目", es: "Elementos", de: "Elemente",tw:"項目", uk: "Елементи"))).as_ptr());
    glass::status_changed(h);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PickerKey { Up, Refresh, Address, Search }

pub(crate) fn picker_shortcut(table: &winrust_common::shortcuts::Table, vk: u32, mods: u32, on_list: bool) -> Option<PickerKey> {
    use winrust_common::shortcuts::{Action, MOD_ALT, MOD_CONTROL, MOD_WIN};
    let allow_in_edit = mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) != 0 || matches!(vk, 0x70..=0x87);
    if on_list && table[Action::ExplorerParent as usize].matches(mods, vk) {
        return Some(PickerKey::Up);
    }
    if (on_list || allow_in_edit) && table[Action::ExplorerRefresh as usize].matches(mods, vk) {
        return Some(PickerKey::Refresh);
    }
    if (on_list || allow_in_edit) && table[Action::ExplorerAddress as usize].matches(mods, vk) {
        return Some(PickerKey::Address);
    }
    if (on_list || allow_in_edit) && table[Action::ExplorerSearch as usize].matches(mods, vk) {
        return Some(PickerKey::Search);
    }
    None
}


//! The dialog's message loop: what its keys and buttons do until there is an answer.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::tf;

/// The dialog's timers: a look at the host's own dialog, and the search in the subfolders.
const WATCH: usize=1;
const FIND: usize=2;

pub(super) unsafe fn run(h: HWND,v: &View,ask: &Ask) -> Choice {
    let (host,types)=(ask.host,&ask.types);
    let Ok(reader)=listing::Reader::new(h as isize,types.iter().map(|t|t.1.clone()).collect()) else { return Choice::Windows };
    let control=|id| GetDlgItem(h,id);
    let set=|id,s:&str| {
        SetDlgItemTextW(h,id,w(s).as_ptr());
        if id==STATUS { glass::status_changed(h); }
    };
    let load=|path:PathBuf,accept:Option<Mode>| {
        if path.as_os_str().is_empty() { return false; }
        set(STATUS,t!("Загрузка…","Loading…",ja:"読み込み中…",pt:"Carregando…",zh:"加载中…", es: "Cargando…", de: "Wird geladen…",tw:"載入中…", uk: "Завантаження…"));
        EnableWindow(control(LIST),0);
        v.busy.set(true);
        KillTimer(h,FIND);
        reader.request(path,accept)
    };
    let mut history=Vec::<PathBuf>::new();
    let mut current=PathBuf::new();
    let mut back=false;
    let mut typed=false; // the folder on its way was typed as the name of the file to save
    let mut mask=ask.kind;
    let mut waits=0;
    let mask_of=|i:usize|types.get(i).map_or("*.*",|t|t.1.as_str());
    let naming=|on:bool| {
        ShowWindow(control(NEWNAME),if on { SW_SHOW } else { SW_HIDE });
        layout(h,v);
        SetFocus(control(if on { NEWNAME } else { LIST }));
    };
    if !load(ask.folder.clone().unwrap_or_else(places::home),None) { return Choice::Windows; }
    winrust_common::glass::appear(h,SW_SHOWNORMAL);
    if host.is_null() { SetForegroundWindow(h); } else {
        winrust_common::fg::force(h);
        // the host's dialog goes only now: hidden while it was in front, Windows would bring another program there
        if !companion::hide(host) || SetTimer(h,WATCH,200,None)==0 { return Choice::Windows; }
    }
    SetFocus(control(NAME));
    // the name is ready to be typed over, its ending stays
    let stem=Path::new(&ask.name).file_stem().map_or(0,|s|s.to_string_lossy().encode_utf16().count());
    SendMessageW(control(NAME),EM_SETSEL,0,stem as _);
    let mut m=MSG::default();
    while IsWindow(h)!=0 {
        let result=GetMessageW(&mut m,null_mut(),0,0);
        if result <= 0 {
            if result==0 { PostQuitMessage(m.wParam as i32); return Choice::Windows; }
            return Choice::Cancel;
        }
        if m.hwnd==h && m.message==READY {
            let Some(answer)=reader.next() else { continue };
            if let listing::Result::Found(more,last)=answer {
                v.rows.borrow_mut().extend(more);
                v.busy.set(!last);
                refresh(h,v,types,true);
                continue;
            }
            EnableWindow(control(LIST),1);
            v.busy.set(false);
            match answer {
                listing::Result::Found(..)=>{} // above
                listing::Result::File(p)=>return Choice::File(p),
                listing::Result::Replace(p,old)=>{
                    if replace(h,&old) { return Choice::Replace(p); }
                    set(LOCATION,&current.to_string_lossy());
                    refresh(h,v,types,true);
                    SetFocus(control(NAME));
                }
                listing::Result::Folder(p,rows)=>{
                    let first=current.as_os_str().is_empty(); // the name the program gave stays
                    let again=current==p; // read anew: the search goes on
                    if back { history.pop(); }
                    else if !current.as_os_str().is_empty() && current!=p { history.push(current); }
                    current=p;
                    set(LOCATION,&current.to_string_lossy());
                    if v.mode==Mode::Save && typed { set(NAME,&ask.name); } else if v.mode!=Mode::Save && !first { set(NAME,""); }
                    v.own.set(rows.len());
                    *v.rows.borrow_mut()=rows;
                    if GetWindowTextLengthW(control(QUERY))>0 { if again { SetTimer(h,FIND,1,None); } else { set(QUERY,""); } }
                    refresh(h,v,types,false);
                    mark(h,v,&current);
                    EnableWindow(control(BACK),!history.is_empty() as _);
                }
                listing::Result::Failed=>{
                    if current.as_os_str().is_empty() { return Choice::Windows; }
                    set(LOCATION,&current.to_string_lossy());
                    set(STATUS,t!("Файл или папка недоступны","File or folder unavailable",ja:"ファイルまたはフォルダーが利用できません",pt:"Arquivo ou pasta indisponível",zh:"文件或文件夹不可用", es: "Archivo o carpeta no disponible", de: "Datei oder Ordner nicht verfügbar",tw:"檔案或資料夾無法使用", uk: "Файл або тека недоступні"));
                }
            }
            (back,typed)=(false,false);
            continue;
        }
        let key=(m.message==WM_KEYDOWN || m.message==WM_SYSKEYDOWN) && (m.hwnd==h || IsChild(h,m.hwnd)!=0);
        let action=if m.message==ACTION && m.hwnd==h {
            Some(((m.wParam & 0xffff) as i32,(m.wParam>>16) as u32))
        } else if key && m.hwnd != control(TYPES) {
            let vk=m.wParam as u32;
            let mods=winrust_common::shortcuts::current_mods();
            let on_list=m.hwnd==control(LIST);
            match m.wParam as u16 {
                VK_ESCAPE if m.hwnd==control(NEWNAME)=>{ naming(false);continue; }
                VK_ESCAPE if m.hwnd==control(QUERY) && GetWindowTextLengthW(m.hwnd)>0=>{ set(QUERY,"");continue; }
                VK_ESCAPE=>Some((IDCANCEL,0)),
                VK_RETURN | VK_DOWN if m.hwnd==control(QUERY)=>{ list::enter(control(LIST),v);continue; }
                VK_RETURN if m.lParam & (1<<30)!=0=>continue,
                VK_RETURN if m.hwnd==control(LOCATION)=>Some((LOCATION,0)),
                VK_RETURN if m.hwnd==control(NEWNAME)=>Some((NEWNAME,0)),
                VK_RETURN if on_list=>Some(if list::chosen(v).len()>1 { (IDOK,0) } else { (LIST,LBN_DBLCLK) }),
                VK_RETURN if matches!(GetDlgCtrlID(m.hwnd),BACK|UP|NEW|NATIVE|IDCANCEL|PLACE..)=>Some((GetDlgCtrlID(m.hwnd),0)),
                VK_RETURN=>Some((IDOK,0)),
                _=>match picker_shortcut(&winrust_common::shortcuts::snapshot(), vk, mods, on_list) {
                    Some(PickerKey::Up)=>Some((UP,0)),
                    Some(PickerKey::Refresh)=>Some((LOCATION,0)),
                    k @ Some(PickerKey::Address | PickerKey::Search)=>{
                        let c=control(if k==Some(PickerKey::Address) { LOCATION } else { QUERY });
                        SetFocus(c);SendMessageW(c,EM_SETSEL,0,-1);continue;
                    }
                    None=>None,
                },
            }
        } else { None };
        if let Some((id,event))=action {
            let path=match id {
                IDCANCEL=>return Choice::Cancel,
                NATIVE=>return Choice::Windows,
                QUERY if event==EN_CHANGE => {
                    // the rows here at once, what is in the subfolders a moment after the last key
                    v.rows.borrow_mut().truncate(v.own.get());
                    let words=GetWindowTextLengthW(control(QUERY))>0;
                    if IsWindowEnabled(control(LIST))!=0 {
                        reader.stop();
                        v.busy.set(words);
                        if words { SetTimer(h,FIND,250,None); } else { KillTimer(h,FIND); }
                    }
                    refresh(h,v,types,false);
                    continue;
                }
                LIST if event==list::SORTED => { refresh(h,v,types,true);continue; }
                TYPES if event==CBN_SELCHANGE => {
                    let now=SendMessageW(control(TYPES),CB_GETCURSEL,0,0).max(0) as usize;
                    if v.mode==Mode::Save { set(NAME,&names::switch(&text(control(NAME)),mask_of(mask),mask_of(now))); }
                    mask=now;
                    refresh(h,v,types,false);
                    continue;
                }
                NEW=>{
                    let on=!shown(h,NEWNAME);
                    naming(on); // the field scrolls its text away while it has no width
                    if on {
                        let name=(1..).map(|i|if i==1 { new_folder().to_string() } else { format!("{} ({i})",new_folder()) }).find(|n|!current.join(n).exists());
                        set(NEWNAME,&name.unwrap_or_default());
                        SendMessageW(control(NEWNAME),EM_SETSEL,0,-1);
                    }
                    continue;
                }
                NEWNAME if event==0=>{
                    let name=text(control(NEWNAME));
                    let name=name.trim();
                    // one folder here, never a path to elsewhere
                    if name.is_empty() || name.contains(['\\','/',':']) || current.as_os_str().is_empty() { continue; }
                    let path=current.join(name);
                    if std::fs::create_dir(&path).is_err() {
                        set(STATUS,t!("Не удалось создать папку","Could not create the folder",ja:"フォルダーを作成できませんでした",pt:"Não foi possível criar a pasta",zh:"无法创建文件夹", es: "No se pudo crear la carpeta", de: "Ordner konnte nicht erstellt werden",tw:"無法建立資料夾", uk: "Не вдалося створити теку"));
                        continue;
                    }
                    naming(false);
                    Some((path,None))
                }
                LIST if event==LBN_SELCHANGE || event==LBN_DBLCLK=>{
                    let Some(i)=list::current(v) else { continue };
                    let (name,dir)={ let rows=v.rows.borrow();(rows[i].name.clone(),rows[i].dir) };
                    if event==LBN_SELCHANGE {
                        let files=if v.many { selected(v) } else { Vec::new() };
                        if files.len()>1 { set(NAME,&names::join(&files)); } else if !dir || v.mode!=Mode::Save { set(NAME,&name); }
                        continue;
                    }
                    // in a folder dialog a double click goes into the folder, only the button takes it
                    Some((current.join(name),(!dir).then_some(v.mode)))
                }
                BACK=>history.last().cloned().map(|p|(p,None)),
                UP=>current.parent().map(|p|(p.to_owned(),None)),
                PLACE.. =>v.places.get((id-PLACE) as usize).map(|p|(p.path.clone(),None)),
                LOCATION|IDOK if event==0=>{
                    let value=text(control(if id==IDOK { NAME }else{ LOCATION }));
                    // while the next folder is on its way the name would still go to the last one
                    if current.as_os_str().is_empty() || id==IDOK && IsWindowEnabled(control(LIST))==0 { continue; }
                    if v.many && id==IDOK {
                        let files=names::split(&value);
                        if files.len()>1 { return Choice::Files(files.into_iter().map(|f|current.join(f)).collect()); }
                    }
                    let target=value.trim().trim_matches('"');
                    if target.is_empty() && v.mode==Mode::Folder && id==IDOK { return Choice::File(current); }
                    if target.is_empty() { continue; }
                    typed=id==IDOK && v.mode==Mode::Save;
                    // a folder keeps its name, a file gets the ending of its type
                    let path=current.join(target);
                    let path=if typed && !path.is_dir() { current.join(names::complete(target,mask_of(mask),|e|winrust_common::reg::exists(&format!(r"HKCR\.{e}"),None))) } else { path };
                    Some((path,(id==IDOK).then_some(v.mode)))
                }
                _=>None,
            };
            if let Some((path,accept))=path {
                back=id==BACK;
                if !load(path,accept) { return Choice::Windows; }
            }
        } else {
            if m.message==WM_TIMER && m.hwnd==h && m.wParam==FIND {
                KillTimer(h,FIND);
                let words=listing::words(&text(control(QUERY)));
                if words.is_empty() { v.busy.set(false);refresh(h,v,types,true); } else { v.busy.set(true);reader.find(current.clone(),words); }
                continue;
            }
            // the mouse's own key for back
            if m.message==WM_XBUTTONUP && (m.wParam>>16) as u16==XBUTTON1 { PostMessageW(h,ACTION,BACK as _,0);continue; }
            if m.message==WM_TIMER && m.hwnd==h && m.wParam==WATCH && !host.is_null() {
                // some hosts show their dialog once more on the first idle cycle; it is transparent, but would take clicks
                if IsWindowVisible(host)!=0 { waits+=1; }
                if IsWindow(host)==0 || waits>10 || IsWindowVisible(host)!=0 && !companion::hide(host) { return Choice::Windows; }
                // the window behind the dialog takes no input: whoever goes there wants the dialog
                let (front,owner)=(GetForegroundWindow(),GetWindow(host,GW_OWNER));
                companion::stay_before(h,owner);
                if !front.is_null() && front==owner { winrust_common::fg::force(h); }
                continue;
            }
            if IsDialogMessageW(h,&m)==0 { TranslateMessage(&m);DispatchMessageW(&m); }
        }
    }
    Choice::Windows
}

/// The files among the selected rows.
fn selected(v: &View) -> Vec<String> {
    let rows=v.rows.borrow();
    list::chosen(v).into_iter().map(|i|&rows[i]).filter(|r|!r.dir).map(|r|r.name.clone()).collect()
}

/// The question before `old` is replaced; "No" has the keyboard.
unsafe fn replace(h: HWND,old: &Path) -> bool {
    let name=old.file_name().unwrap_or_default().to_string_lossy();
    let ask=tf!("Заменить файл «{name}»?\nВ этой папке он уже есть.","Replace “{name}”?\nIt already exists in this folder.",ja:"「{name}」を置き換えますか？\nこのフォルダーに既に存在します。",pt:"Substituir “{name}”?\nEle já existe nesta pasta.",zh:"替换“{name}”？\n此文件夹中已存在该文件。", es: "¿Reemplazar «{name}»?\nYa existe en esta carpeta.", de: "„{name}“ ersetzen?\nDie Datei gibt es in diesem Ordner schon.",tw:"取代「{name}」？\n此資料夾中已有此檔案。", uk: "Замінити «{name}»?\nУ цій папці він уже є.");
    winrust_common::glass::MessageBoxW(h,w(&ask).as_ptr(),w(t!("Сохранить","Save",ja:"保存",pt:"Salvar",zh:"保存", es: "Guardar", de: "Speichern",tw:"儲存", uk: "Зберегти")).as_ptr(),MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2)==IDYES
}

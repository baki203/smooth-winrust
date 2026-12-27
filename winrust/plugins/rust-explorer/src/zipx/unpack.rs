//! Unpacking a ZIP: the folders first, then the files side by side. For small files most of the time goes into creating them and
//! the virus scan, for large ones into inflating; both run on several threads.
use super::{inflate::inflate, read::{Entry, central_directory, u16_at, u32_at}, safe_path, unused, write::{from_dos, set_mtime}, crc::crc32};
use std::{collections::HashSet, fs::{self, File}, io::{self, BufReader, BufWriter, Read, Write}, os::windows::fs::FileExt, path::{Path, PathBuf}};
use std::sync::{Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};

struct Item { name: String, path: PathBuf, e: Entry }

/// The archive from `at` on. Every thread has its own place in the one open file.
struct From<'a> { f: &'a File, at: u64 }

impl Read for From<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.f.seek_read(buf, self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

pub(super) fn extract_where(archive: &Path, out: &Path, pick: impl Fn(&str) -> Option<String>, total: impl FnOnce(u64), step: impl FnMut(u64) -> bool + Send) -> Result<(), String> {
    let mut f = File::open(archive).map_err(|e| e.to_string())?;
    let mut entries = vec![];
    central_directory(&mut f, |name, e| entries.push((name.into_owned(), e))).map_err(|e| e.to_string())?;
    // a name that leads out of the folder refuses the whole archive, before anything is made
    for (name, _) in &entries {
        if let Some(rel) = pick(name) { safe_path(out, &rel)?; }
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (mut size, mut dirs, mut files, mut again) = (0, vec![], vec![], vec![]);
    let (mut seen, mut made) = (HashSet::new(), HashSet::from([out.to_path_buf()]));
    for (name, e) in entries {
        let Some(rel) = pick(&name) else { continue };
        size += e.usize;
        let Some(path) = safe_path(out, &rel)? else { continue };
        let folder = name.ends_with(['/', '\\']);
        let dir = if folder { Some(path.as_path()) } else { path.parent() };
        if let Some(d) = dir.filter(|d| !made.contains(*d)) {
            fs::create_dir_all(d).map_err(|x| format!("{name}: {x}"))?;
            made.insert(d.to_path_buf());
        }
        if folder {
            dirs.push((path, from_dos(e.time)));
        } else {
            // of several with one name the first keeps it: the others wait until it is there
            let list = if seen.insert(path.to_string_lossy().to_lowercase()) { &mut files } else { &mut again };
            list.push(Item { name, path, e });
        }
    }
    total(size);
    files.sort_by_key(|i: &Item| std::cmp::Reverse(i.e.csize >> 24)); // a large one started last would keep one thread busy alone
    let step = Mutex::new(step);
    let threads = crate::jobs::unpack_threads(archive, out);
    for (list, threads) in [(&files, threads), (&again, 1)] {
        side_by_side(list, threads, &|item, go_on| unpack(&f, item, &mut |n| go_on() && step.lock().unwrap_or_else(|e| e.into_inner())(n)))?;
    }
    for (p, t) in dirs.into_iter().rev().filter_map(|(p, t)| Some((p, t?))) {
        set_mtime(&p, t); // last and deepest first: writing into a folder changes its time
    }
    Ok(())
}

/// Calls `work` for each item. The first error ends it all and is the answer; `work` learns of it from its second argument.
fn side_by_side(items: &[Item], threads: usize, work: &(impl Fn(&Item, &dyn Fn() -> bool) -> Result<(), String> + Sync)) -> Result<(), String> {
    let (next, stop, error) = (AtomicUsize::new(0), AtomicBool::new(false), Mutex::new(None));
    let run = || while !stop.load(Relaxed) && let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
        if let Err(e) = work(item, &|| !stop.load(Relaxed)) {
            error.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(e);
            stop.store(true, Relaxed);
        }
    };
    if threads.min(items.len()) < 2 { run() } else {
        std::thread::scope(|s| for _ in 0..threads.min(items.len()) { s.spawn(|| { crate::jobs::polite_cpu(); run() }); });
    }
    error.into_inner().unwrap_or_else(|e| e.into_inner()).map_or(Ok(()), Err)
}

/// A new file at `path`, or beside it when the name is taken. Never opens one that is there.
fn create(path: &Path) -> io::Result<File> {
    let mut path = path.to_path_buf();
    loop {
        match File::options().write(true).create_new(true).open(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_file() => path = unused(path),
            r => return r,
        }
    }
}

fn unpack(f: &File, Item { name, path, e }: &Item, step: &mut dyn FnMut(u64) -> bool) -> Result<(), String> {
    if e.flags & 1 != 0 {
        return Err(format!("{name}: {}", winrust_common::t!("Зашифрованные файлы не поддерживаются", "encrypted entries are not supported", zh: "暂不支持加密文件", tw: "不支援加密檔案", ja: "暗号化ファイルはサポートされていません", pt: "Entradas criptografadas não são aceitas", cs: "Šifrované položky nejsou podporovány", es: "No se admiten entradas cifradas", de: "Verschlüsselte Einträge werden nicht unterstützt", fr: "Entrées chiffrées non prises en charge", tr: "Şifreli girdiler desteklenmiyor", ko: "암호화된 항목은 지원되지 않습니다", uk: "Зашифровані файли не підтримуються")));
    }
    let ctx = |x: io::Error| if x.kind() == io::ErrorKind::Interrupted { "cancelled".to_string() } else { format!("{name}: {x}") };
    // the header, the name and a small file in one go
    let mut src = BufReader::with_capacity((e.csize.saturating_add(1024 + name.len() as u64)).min(1 << 16) as usize, From { f, at: e.offset });
    let mut lh = [0; 30];
    src.read_exact(&mut lh).map_err(ctx)?;
    if u32_at(&lh, 0) != 0x0403_4b50 {
        return Err(format!("{name}: {}", winrust_common::t!("Повреждён локальный заголовок", "broken local header", zh: "本地文件头已损坏", tw: "本機檔頭已損毀", ja: "ローカルヘッダーが破損しています", pt: "Cabeçalho local danificado", cs: "Poškozená místní hlavička", es: "Encabezado local dañado", de: "Lokaler Dateikopf beschädigt", fr: "En-tête local endommagé", tr: "Yerel başlık bozuk", ko: "로컬 헤더 손상", uk: "Пошкоджено локальний заголовок")));
    }
    let skip = u16_at(&lh, 26) as u64 + u16_at(&lh, 28) as u64;
    io::copy(&mut (&mut src).take(skip), &mut io::sink()).map_err(ctx)?;
    let mut w = BufWriter::with_capacity(e.usize.min(1 << 20) as usize, create(path).map_err(ctx)?);
    let mut src = src.take(e.csize);
    let (crc, size) = match e.method {
        0 => {
            let (mut crc, mut n, mut buf) = (0u32, 0u64, vec![0u8; e.usize.clamp(1, 1 << 16) as usize]);
            loop {
                let k = src.read(&mut buf).map_err(ctx)?;
                if k == 0 {
                    break;
                }
                crc = crc32(crc, &buf[..k]);
                n += k as u64;
                w.write_all(&buf[..k]).map_err(ctx)?;
                if !step(k as u64) {
                    return Err("cancelled".into());
                }
            }
            (crc, n)
        }
        8 => inflate(src, &mut w, step).map_err(ctx)?,
        m => return Err(format!("{name}: {}", winrust_common::tf!("Метод сжатия {m} не поддерживается", "compression method {m} is not supported", zh: "不支持压缩方法 {m}", tw: "不支援壓縮方法 {m}", ja: "圧縮方式 {m} はサポートされていません", pt: "Método de compressão {m} não aceito", cs: "Metoda komprese {m} není podporována", es: "Método de compresión {m} no admitido", de: "Kompressionsmethode {m} wird nicht unterstützt", fr: "Méthode de compression {m} non prise en charge", tr: "{m} sıkıştırma yöntemi desteklenmiyor", ko: "압축 방식 {m}은 지원되지 않습니다", uk: "Метод стиснення {m} не підтримується"))),
    };
    let file = w.into_inner().map_err(|x| ctx(x.into_error()))?;
    if let Some(t) = from_dos(e.time) {
        let _ = file.set_modified(t);
    }
    if crc != e.crc || size != e.usize {
        return Err(format!("{name}: {}", winrust_common::t!("Данные повреждены (не совпадает контрольная сумма или размер)", "the data is damaged (checksum or size differs)", zh: "数据已损坏（校验和或大小不符）", tw: "資料已損毀（總和檢查碼或大小不符）", ja: "データが破損しています（チェックサムまたはサイズが不一致）", pt: "Dados danificados (soma de verificação ou tamanho incorreto)", cs: "Poškozená data (nesouhlasí kontrolní součet nebo velikost)", es: "Datos dañados (suma de comprobación o tamaño distinto)", de: "Daten beschädigt (Prüfsumme oder Größe weicht ab)", fr: "Données endommagées (somme de contrôle ou taille incorrecte)", tr: "Veri bozuk (sağlama toplamı veya boyut farklı)", ko: "데이터 손상(체크섬 또는 크기 불일치)", uk: "Дані пошкоджено (контрольна сума або розмір не збігається)")));
    }
    Ok(())
}

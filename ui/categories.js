// File categories shown in the UI, mapped to recovery engine format keys.
// Several keys cover more than one extension:
//   mov  -> mov, mp4, m4v, 3gp, heic     riff -> avi, wav
//   doc  -> doc, xls, ppt (old Office)    zip  -> docx, xlsx, pptx, odt, zip
//   asf  -> wmv, wma                      txt  -> txt, csv, html, rtf ...
window.SALVORA_CATEGORIES = [
  { id: "photos", icon: "🖼", name: "Photos", desc: "JPG, PNG, WEBP, HEIC, RAW…",
    keys: ["jpg", "png", "gif", "bmp", "riff", "tif", "psd", "crw", "orf", "raf", "rw2", "mrw", "raw", "ico", "pcx", "exr", "bpg", "mov"] },
  { id: "videos", icon: "🎬", name: "Videos", desc: "MP4, MOV, AVI, MKV, WMV…",
    keys: ["mov", "riff", "mkv", "mpg", "asf", "flv", "m2ts", "ts", "dv", "swf", "rm", "mxf"] },
  { id: "documents", icon: "📄", name: "Documents", desc: "Word, Excel, PowerPoint, PDF, text…",
    keys: ["doc", "zip", "pdf", "txt", "indd", "mobi", "chm", "ps", "one", "dvi", "djv"] },
  { id: "audio", icon: "🎵", name: "Audio", desc: "MP3, WAV, FLAC, OGG, M4A…",
    keys: ["mp3", "flac", "ogg", "ape", "amr", "aif", "mid", "au", "ra", "riff", "mov", "asf", "caf"] },
  { id: "archives", icon: "🗜", name: "Archives", desc: "ZIP, RAR, 7Z, ISO…",
    keys: ["zip", "rar", "7z", "gz", "bz2", "cab", "iso", "lzh", "arj", "lz", "xz"] },
  { id: "email", icon: "✉", name: "Email & databases", desc: "PST, SQLite, Access, QuickBooks…",
    keys: ["pst", "dbx", "sqlite", "mdb", "accdb", "qbb", "dbf", "fdb", "kdbx"] },
  { id: "everything", icon: "✦", name: "Everything", desc: "All 480+ supported formats", keys: [] },
];

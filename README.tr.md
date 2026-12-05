<h1 align="center">Zen Browser Lite (Saf Rust)</h1>

<p align="center">
  <a href="https://github.com/m3lonxd/zen-browser-lite/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/m3lonxd/zen-browser-lite/ci.yml?branch=main&style=flat-square&label=CI" alt="CI durumu"></a>
  <img src="https://img.shields.io/badge/rust-100%25%20g%C3%BCvenli%20(%23!%5Bforbid(unsafe_code)%5D)-f76f53?style=flat-square" alt="100% Güvenli Rust">
  <img src="https://img.shields.io/badge/platform-Linux%20(Wayland%20%2F%20X11)%20%7C%20macOS%20%7C%20Windows-6287f5?style=flat-square" alt="Platform">
  <a href="./LICENSE"><img src="https://img.shields.io/badge/lisans-MPL--2.0-7a7870?style=flat-square" alt="Lisans: MPL-2.0"></a>
</p>

<p align="center"><a href="./README.md">English</a> · <b>Türkçe</b></p>

**Zen Browser Lite**, sıfır C++ tarayıcı motoru, sıfır Electron ve sıfır sistem WebView sarmalayıcısı olmadan **%100 saf Rust** (`#![forbid(unsafe_code)]`) ile yazılmış, aşırı hızlı ve çok az kaynak tüketen modern bir web tarayıcısıdır.

> Resmi Zen ikilisi üzerine kurulan eski v1 sürümüne [`archive/zen-browser-lite-v1`](../../tree/archive/zen-browser-lite-v1) dalından ulaşabilirsiniz.

---

## Saf Rust Mimarisi

| Katman | Rust Crate Yığını | Görev |
| --- | --- | --- |
| **HTML5 / CSS3 / Düzen / Metin** | `blitz-html` + `blitz-dom` (`html5ever` + `Stylo` + `Taffy` + `Parley`) | Standartlara uygun ayrıştırma, paralel CSS çözümleme, Flexbox/Grid ve metin şekillendirme |
| **2D / SVG Rasterizasyon** | `blitz-paint` + `anyrender_vello_cpu` | Çok iş parçacıklı SIMD CPU boyama; sayfa değişmedikçe sıfır yeniden çizim |
| **JavaScript Motoru** | `boa_engine` | Döngü ve özyineleme limitli güvenli saf Rust ECMAScript sandbox |
| **Reklam & İzleyici Kalkanı** | `adblock` (Brave motoru) | 182+ dahili EasyList/EasyPrivacy kuralı + özel `.txt` filtre klasörü; ağ öncesi engelleme |
| **Ağ & TLS** | `reqwest` (`rustls-tls`) + LRU Önbellek | OpenSSL'siz saf Rust HTTP/2 + TLS 1.3 ve sıkı 16 MiB LRU önbellek |
| **Masaüstü Arayüz** | `eframe` / `egui` (`glow`) | Zen koyu arayüzü: dikey sekmeler, çalışma alanları, Split View, Kompakt Mod, Komut Paleti |

### Workspace Modülleri

| Crate | Amaç |
| --- | --- |
| `crates/zen-adblock` | İş parçacığı güvenli `AdblockShield`, dahili kurallar, özel filtre yükleyici, site izin listesi |
| `crates/zen-memory` | `MemoryTier` (`Lite` / `Max`), bellek baskısı eşikleri, Linux `/proc/self/smaps_rollup` PSS/RSS ölçümü |
| `crates/zen-tabs` | `BrowserState`, çalışma alanları, ileri/geri geçmişi, `SplitViewLayout`, LRU/boşta `TabSuspender` |
| `crates/zen-net` | `ZenNetClient`, URL / DuckDuckGo arama normalleştirme, 16 MiB `BoundedResourceCache`, `ZenNetProvider` |
| `crates/zen-js` | İki aşamalı güvenli `boa_engine` DOM köprüsü (`document`, `window`, `console`, çalışma limitleri) |
| `crates/zen-engine` | `WebPageView`, dirty-only boyama, `ZenNavigationProvider`, dahili `zen://*` sayfaları |
| `crates/zen-browser` | `zen-lite` ikilisi, `eframe` GUI kabuğu, başsız PNG çizici (`--render-png`) ve `--headless-bench` |

---

## Temel Özellikler

- **Dikey Sekmeler & Sabitlenenler (Essentials)** — Sol kenar çubuğunda kompakt sabit sekme ızgarası, çalışma alanı vurgu renkleri ve sekme kontrolleri.
- **Çalışma Alanları (Workspaces)** — İzole sekme grupları (*Genel*, *Geliştirme*, *Araştırma* ve `+` ile özel alanlar / `Ctrl+1..9`).
- **Komut Paleti (`Ctrl+K`)** — Açık sekmeler, çalışma alanları, tarayıcı komutları, URL ve DuckDuckGo HTML araması arasında anlık geçiş.
- **Split View (`Ctrl+Shift+S`)** — Sürüklenebilir bölme çizgisiyle yan yana veya alt alta bölünmüş görünüm.
- **Kompakt Mod (`Alt+S` / `Ctrl+B`)** — Kenar çubuğunu ince bir şeride daraltarak içerik alanını maksimuma çıkarır.
- **Agresif Sekme Uyutucu (`Lite` ve `Max` modları)** — Boşta kalan arka plan sekmelerinin `WebPageView`, DOM ve piksel tamponlarını bellekten tamamen düşürür (başlık, geçmiş ve kaydırma konumu korunur); aktif, split içindeki, `zen://` ve sabitlenen sekmeleri korur.
- **Canlı Bellek Monitörü (`zen://memory`)** — Üst çubukta gerçek zamanlı PSS/RSS göstergesi ve tüm sekmelerin yaşam döngüsü tablosu.
- **Dahili Reklam & İzleyici Engelleyici** — Sekme bazlı engelleme sayacı ve site izin listesi desteğiyle yüksek hızlı Rust `adblock` motoru.

---

## Ölçülen Performans (`--headless-bench`)

Debian 13 (`x86_64`) üzerinde `./target/release/zen-lite --headless-bench` ile ölçülmüştür:

| Ölçüm | Gerçek Sonuç |
| --- | --- |
| Strip edilmiş release ikilisi (`target/release/zen-lite`) | **35 MB** |
| Başlangıç bellek tüketimi | **5.9 MB PSS** / **11.5 MB RSS** |
| 7 tam HTML/CSS/SVG/JS sekmesi (1280×800) çizimi | **85.4 MB PSS** / **109.2 MB RSS** (**314.7 ms** toplam) |
| 6 arka plan sekmesi uyutulduktan sonra (`Lite` mod) | **60.4 MB PSS** / **70.6 MB RSS** (**%−29.2 PSS**, **%−35.3 RSS**) |
| Saf Rust `adblock` filtreleme hızı | **646.857 kontrol/sn** (182 kural) |

---

## Derleme ve Çalıştırma

Rust gerektirir (`edition = "2024"`, `rustc 1.97.0` ile doğrulandı):

```bash
# Derle ve tarayıcıyı başlat
cargo run --release --bin zen-lite

# Doğrudan ultra düşük bellekli Max modunda başlat
cargo run --release --bin zen-lite -- --tier max --url https://en.wikipedia.org/wiki/Rust_(programming_language)

# Herhangi bir URL'yi 1280x800 PNG olarak başsız çiz
./target/release/zen-lite --render-png /tmp/zen-newtab.png --url zen://newtab

# Dahili çoklu sekme bellek ve adblock kıyaslamasını çalıştır
./target/release/zen-lite --headless-bench
```

`~/.config/zen-browser-lite/filters/` klasörüne koyacağınız özel `.txt` (EasyList uyumlu) filtre dosyaları başlangıçta otomatik yüklenir.

---

## Klavye Kısayolları

| İşlem | Kısayol |
| --- | --- |
| Komut Paleti | `Ctrl+K` |
| Adres Çubuğuna Odaklan | `Ctrl+L` |
| Yeni Sekme / Sekmeyi Kapat | `Ctrl+T` / `Ctrl+W` |
| Kapatılan Son Sekmeyi Aç | `Ctrl+Shift+T` |
| Split View Aç / Kapat | `Ctrl+Shift+S` |
| Kompakt Mod Aç / Kapat | `Alt+S` veya `Ctrl+B` |
| Arka Plan Sekmelerini Hemen Uyut | `Ctrl+Alt+Z` |
| Çalışma Alanı Değiştir | `Ctrl+1..9` |
| Geri / İleri / Yenile | `Alt+←` / `Alt+→` / `Ctrl+R` (`F5`) |
| Yakınlaştır / Uzaklaştır / Sıfırla | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Pencere / Palet Kapat | `Escape` |

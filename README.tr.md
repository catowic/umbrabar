<p align="center">
  <img src="assets/logo.png" width="136" alt="UmbraBar Logo" />
</p>

<h1 align="center">UmbraBar</h1>

<p align="center">
  <b>WebView2 veya Electron kullanmadan %100 Saf Native Rust (Win32 + Direct2D + DirectWrite) ile geliştirilmiş ultra hafif (~8 MB RAM) Windows 10/11 masaüstü durum çubuğu.</b>
</p>

<p align="center">
  <a href="https://github.com/catowic/umbrabar/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/catowic/umbrabar/build.yml?branch=main&style=flat-square&label=Build" alt="Build Status" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6?style=flat-square&logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/Language-Rust-F74C00?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/RAM-~8%20MB-00E5FF?style=flat-square" alt="RAM" />
  <img src="https://img.shields.io/badge/License-MIT-A855F7?style=flat-square" alt="License" />
</p>

<p align="center">
  <a href="README.md">🇬🇧 English Documentation</a> · <b>🇹🇷 Türkçe</b>
</p>

---

## Neden UmbraBar?

| Özellik | **UmbraBar** | **Zebar** | **YASB** |
| :--- | :--- | :--- | :--- |
| **Altyapı** | Saf Native Rust (`Win32` + `Direct2D`) | Tauri + WebView2 (Chromium) | Python + PyQt6 |
| **Boşta RAM Tüketimi** | **~8 MB** | ~150 – 250+ MB | ~75 – 120+ MB |
| **Boşta CPU Kullanımı** | **%0.0** | %0.2 – %1.5 | %0.2 – %1.0 |
| **Dosya Boyutu** | **~1.1 MB** (tek `.exe`) | WebView2 çalışma zamanı + paket | Python + Qt DLL paketleri |
| **Yerleşik Açılır Paneller** | **Takvim, Ses + Çıkış Seçici, Wi-Fi, Bluetooth, Tema Ayarları** | Özel HTML/JS bileşenleri | Widget pencereleri |

---

## Öne Çıkan Özellikler

- **Ultra Düşük Kaynak Tüketimi:** WebView içermez; Direct2D vektörel çizim motoru, DirectWrite metin motoru ve 32-bit Premultiplied Alpha `UpdateLayeredWindow` katmanı sayesinde yalnızca **~8 MB özel bellek (Private RAM)** ve boşta **%0 CPU** tüketir.
- **Yüzen Adalar (`island`) & Tam Çubuk (`bar`):**
  - `island` modunda Sol, Merkez ve Sağ modül grupları bağımsız yuvarlatılmış adalar halinde çizilir; adalar arasındaki şeffaf boşluklar (`alpha = 0`) tamamen **arkadaki pencerelere tıklanabilir (click-through)** yapıdadır.
- **5 Tema Uyumlu Etkileşimli Aşağı Açılır Panel (Flyouts):**
  - **Takvim Paneli (`Saat` üzerine sol tık):** Canlı saniyeli büyük dijital saat, tarih, aylar arası gezinme (`‹` / `›` ve fare tekerleği) ve 6×7 aylık takvim ızgarası.
  - **Ses Paneli (`Ses` üzerine sol tık):** Fareyle sürüklenebilir canlı ses kaydırıcısı (slider), hızlı yüzde tuşları, sessize alma ve **tek tıkla varsayılan ses çıkış cihazı (Hoparlör / Kulaklık) değiştirme**.
  - **Bluetooth Paneli (`Bluetooth` üzerine sol tık):** Yerleşik WinRT Radyo API'si ile **tek tıkla Bluetooth Aç / Kapat**, bağlı ve eşleştirilmiş cihaz listesi.
  - **Wi-Fi ve Ağ Paneli (`Ağ` üzerine sol tık):** **Tek tıkla Wi-Fi Aç / Kapat**, anlık `↓ / ↑` ağ trafiği, çevredeki Wi-Fi ağlarını tarama ve kayıtlı ağlara doğrudan tek tıkla bağlanma / bağlantıyı kesme.
  - **Tema Uyumlu Ayarlar Menüsü (Çubuğa veya Tepsi simgesine sağ tık):** Klasik beyaz Windows menüsü yerine aktif temanın renkleriyle çizilen canlı ayarlar paneli; temayı değiştirdiğiniz anda menü ve çubuk gerçek zamanlı renk değiştirir.
- **Akıllı Pencere ve Oyun Davranışı:**
  - **Tam Ekran Oyun & Video Gizleme (`hide_on_fullscreen = true`):** DirectX/Vulkan özel (Exclusive) veya çerçevesiz (Borderless) tam ekran oyunlarda, YouTube ve F11 tam ekran videolarda bar tamamen gizlenir (%0.00 yük).
  - **Büyütülmüş Pencerede Sade Mod (`clock_only_when_maximized = true`):** `reserve_space = false` iken pencere büyütüldüğünde sekmelere ve sağ üst `- □ ×` tuşlarına engel olmamak için ortada yalnızca **Saat + Masaüstünü Göster** kalır; `reserve_space = true` (AppBar) açıldığında ise tüm sekmeler görünür.
  - **Windows Görev Çubuğu Yönetimi:** Sağ tık ayarlarından Windows'un kendi görev çubuğunu **Normal**, **Oto-Gizle** veya **Tam Gizle** (UmbraBar kapanınca otomatik geri gelir) modlarına alabilirsiniz.
- **Otomatik Pencere Yöneticisi Algılama (`wm_mode = "auto"`):**
  - **GlazeWM** (WebSocket `ws://127.0.0.1:6123`), **Komorebi** (`komorebic`) ve **Standart Windows 10/11 Sanal Masaüstleri** ile kutudan çıktığı gibi çalışır.
- **Canlı Yapılandırma Yenileme (Hot-Reload):** `config.toml` dosyasını kaydettiğiniz anda yeniden başlatmaya gerek kalmadan güncellenir.

---

## Kurulum

### Seçenek 1: Kurulum Sihirbazı (`umbrabar-setup.exe`) — *Önerilen*
[**Releases**](https://github.com/catowic/umbrabar/releases) sayfasından `umbrabar-setup.exe` dosyasını indirip çalıştırın. Özel karanlık temalı kurulum sihirbazı:
- Uygulamayı `%LOCALAPPDATA%\Programs\UmbraBar` klasörüne kurar (yönetici izni gerektirmez),
- Masaüstü ve Başlat Menüsü kısayollarını oluşturur,
- İsteğe bağlı olarak Windows başlangıcına ekler,
- Windows **Ayarlar → Uygulamalar → Yüklü Uygulamalar** listesine kaldırıcı (`umbrabar-uninstall.exe`) kaydını ekler.

### Seçenek 2: Kaynaktan Derleme
Gereksinimler: **Rust (MSVC)** ve **Visual Studio C++ Build Tools (Windows 10/11 SDK)**.

```powershell
git clone https://github.com/catowic/umbrabar.git
cd umbrabar
.\build.ps1
```

Bu komut sırasıyla hem `target\release\umbrabar.exe` uygulamasını hem de tek dosya kurulum sihirbazı olan `target\release\umbrabar-setup.exe` paketini üretir.

---

## Komut Satırı (CLI) Kontrolleri

```powershell
umbrabar.exe --toggle           # Çubuğu gizle / göster
umbrabar.exe --reload           # config.toml dosyasını anında yeniden yükle
umbrabar.exe --quit             # Çubuğu temiz şekilde kapat (AppBar ve görev çubuğunu geri yükler)
umbrabar.exe --enable-startup   # Windows açılışında otomatik başlatmayı etkinleştir
umbrabar.exe --disable-startup  # Windows açılışında otomatik başlatmayı kaldır
umbrabar.exe --config yol.toml  # Özel bir yapılandırma dosyasıyla başlat
```

---

## Yapılandırma (`config.toml`)

UmbraBar sırasıyla şu konumlarda `config.toml` arar:
1. `--config <dosya_yolu>` argümanıyla verilen yol
2. `umbrabar.exe` ile aynı klasördeki `config.toml` (Taşınabilir / Portable mod)
3. Çalışma dizinindeki `config.toml`
4. `%USERPROFILE%\.config\umbrabar\config.toml` (yoksa otomatik oluşturulur)

Hazır temalar: `catppuccin-mocha`, `tokyo-night`, `nord`, `gruvbox-dark`, `cyberpunk`, `fluent-light`.

---

## Lisans

Bu proje [MIT Lisansı](LICENSE) altında lisanslanmıştır.

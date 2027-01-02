# Phase 6: M5 — macOS - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-17
**Phase:** 06-m5-macos
**Areas discussed:** Mac access (asked up front), Package and update, macOS version and permissions, Default engines and desktop, macOS limits in the Portal

The questions were asked in Turkish; option labels are quoted as shown, descriptions are summarized in English.

---

## Mac access

### Is a Mac available for manual checks?

| Option | Description | Selected |
|--------|-------------|----------|
| Kendi Mac'im var | Own Mac |  |
| Ödünç Mac | A friend's Mac, short sessions |  |
| Bulut Mac kiralarım | Rented cloud Mac |  |
| Yalnızca CI | CI only; human-eye criteria stay unproven |  |

**User's choice:** Free text: "CI baz alınabilir. otomatik testler ve ekran görüntüleriyle yapılır. insan gözü isteyen başarı kriterlerinde ise görselleri ben görebileceksem bana sunulabilir veya arkadaşımdan macında denemesi için ödünç alabilirim. fakat arkadaşıma sürekli bağlı kalmamak için ya toplu ya da gerçekten gerekliyse yapabiliriz. arkadaşımın mac'ı M2 işlemciliydi büyük ihtimalle, intel işlemcili değildi yani."
**Notes:** CI-based verification, screenshots shown to the maintainer, the friend's Apple Silicon Mac only batched or when indispensable.

### Confirm the verification plan

| Option | Description | Selected |
|--------|-------------|----------|
| Onaylıyorum | Write it as a decision | ✓ |
| Arkadaş oturumu olmasın | No real Mac at all |  |

**User's choice:** Onaylıyorum, plus: "eğer çok gerekliyse WMVare kurup içerisine mac da kurabilirim."
**Notes:** VMware macOS recorded as a last resort with two caveats told to the maintainer: Apple's license allows macOS VMs only on Apple hardware; no Metal GPU in a VMware guest.

---

## Package and update

### Install format and location

| Option | Description | Selected |
|--------|-------------|----------|
| .dmg ile Uygulamalar'a (Önerilen) | Drag to /Applications, own updater, consent at first launch, first-open picture in the dmg | ✓ |
| Kendi kurulum penceremiz | macOS version of sucrose-setup into ~/Applications |  |
| .pkg yükleyici | macOS Installer, admin password, messy uninstall |  |

**User's choice:** .dmg ile Uygulamalar'a (Önerilen)

### Keep privacy grants across updates (code identity)

| Option | Description | Selected |
|--------|-------------|----------|
| Kendi sertifikamız (Önerilen) | Self-signed certificate in CI secrets; grants survive updates | ✓ |
| Yalnızca ad-hoc imza | Grants are asked again after every update |  |

**User's choice:** Kendi sertifikamız (Önerilen)

### Engine packaging on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| Tek universal paket (Önerilen) | One download for everyone, about twice the size |  |
| Mimariye göre iki paket | Separate arm64 and x86_64 dmgs |  |

**User's choice:** Free text: "universal ve mimariye göre iki paket şeklinde ayrı koyalım. kullanıcı bilinçliyse ayrı iki paketten uygunu bulur indirir, bilinçsizse universalı indirir"
**Notes:** Three packages: universal, arm64, x86_64.

### More questions about packaging?

| Option | Description | Selected |
|--------|-------------|----------|
| Bunları da soralım | Ask uninstall, update flavor, libmpv source | ✓ |
| Sonraki konu | Leave them to Claude with defaults |  |

**User's choice:** Bunları da soralım

### (a) Uninstall on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| Kaldır eylemi ve temiz Çöp (Önerilen) | Portal action + login item inside the bundle so Trash leaves nothing | ✓ |
| Yalnızca Çöp'e sürükleme | No action; data stays |  |

**User's choice:** Kaldır eylemi ve temiz Çöp (Önerilen)

### (b) Which package the updater downloads

| Option | Description | Selected |
|--------|-------------|----------|
| Kurulu türü korusun (Önerilen) | Keep the installed flavor | ✓ |
| Her zaman makinenin mimarisi | Always the small per-architecture package |  |

**User's choice:** Kurulu türü korusun (Önerilen)

### (c) libmpv source on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| Önce üçüncü taraf (Önerilen) | Pinned third-party build if trustworthy, else build in CI; confirmed at planning | ✓ |
| Her zaman kendimiz derleyelim | Always build mpv and FFmpeg in CI |  |

**User's choice:** Önce üçüncü taraf (Önerilen)

---

## macOS version and permissions

### Minimum macOS version

| Option | Description | Selected |
|--------|-------------|----------|
| macOS 14.2 (Önerilen) | One audio path (Core Audio taps), light permission, other-apps-silent everywhere | ✓ |
| macOS 13 | Two audio paths, screen recording prompt on 13-14.1 |  |
| macOS 12 | CEF floor; no audio spectrum, separate login item file |  |

**User's choice:** macOS 14.2 (Önerilen)

### When the system audio permission is asked

| Option | Description | Selected |
|--------|-------------|----------|
| Gerektiğinde (Önerilen) | When a SystemAudio theme first starts; denial gives silent data and a Portal note | ✓ |
| İlk açılışta sor | At first launch |  |
| Yalnızca ayarlardan | Only from a setting |  |

**User's choice:** Gerektiğinde (Önerilen)

### Keyboard forwarding and Input Monitoring

| Option | Description | Selected |
|--------|-------------|----------|
| Fare açık klavye isteğe bağlı (Önerilen) | Mouse on, keyboard asks when turned on | ✓ |
| Legacy varsayılanı | Keyboard on by default, prompt at the first web theme |  |

**User's choice:** Fare açık klavye isteğe bağlı (Önerilen)

### Now playing (media session)

| Option | Description | Selected |
|--------|-------------|----------|
| Çalışırsa kullan (Önerilen) | Workaround through an Apple-signed tool, checked at each start, reported unsupported when closed | ✓ |
| Desteklenmiyor de | Unsupported on 15.4+ |  |

**User's choice:** Çalışırsa kullan (Önerilen)

### More questions about versions and permissions?

| Option | Description | Selected |
|--------|-------------|----------|
| Sonraki konu | Close |  |
| Daha fazla soru | More | ✓ |

**User's choice:** Daha fazla soru (asked three times in total; closed at the third check)

### Desktop focus detection

| Option | Description | Selected |
|--------|-------------|----------|
| İzinsiz yaklaşık (Önerilen) | No permission, approximation |  |
| Erişilebilirlik izniyle | Accessibility permission, exact |  |
| Desteklenmiyor | Report unsupported |  |

**User's choice:** Free text: "izinsiz yaklaşım ve erişilebilirlik izniye harmanlansın bence. kullanıcıya sunulur yani bir nevi. vermek isteyen izni verir daha iyi tespit alır, istemeyen vermez daha basit hizmet alır"
**Notes:** Reflected back as: approximation by default, an optional "Grant Accessibility for precise detection" button; confirmed with "Onaylıyorum".

### Remote and Virtual rule lists

| Option | Description | Selected |
|--------|-------------|----------|
| macOS listeleri (Önerilen) | macOS process names + Screen Sharing session, shown at planning | ✓ |
| Windows listesi aynen | Legacy list unchanged |  |

**User's choice:** macOS listeleri (Önerilen)

### Languages of the permission prompt texts

| Option | Description | Selected |
|--------|-------------|----------|
| 25 dilde (Önerilen) | All 25 Portal languages | ✓ |
| Yalnızca İngilizce | English only |  |

**User's choice:** 25 dilde (Önerilen)

### GPU preference

| Option | Description | Selected |
|--------|-------------|----------|
| Çift GPU'lu Intel'de uygula (Önerilen) | Honor on dual-GPU Intel Macs, not applicable elsewhere | ✓ |
| ❌ kalsın | Unsupported |  |

**User's choice:** Çift GPU'lu Intel'de uygula (Önerilen)

### BIOS and motherboard data (serial number)

| Option | Description | Selected |
|--------|-------------|----------|
| Seri numarası hariç (Önerilen) | Mac equivalents without the serial |  |
| Windows'la aynı | Same fields including the serial | ✓ |

**User's choice:** Windows'la aynı
**Notes:** The maintainer chose legacy parity over the recommendation.

### Prompts macOS raises by itself (Local Network, protected folders)

| Option | Description | Selected |
|--------|-------------|----------|
| Gerektiğinde sorsun (Önerilen) | No upfront request; notes on denial | ✓ |
| Kitaplık taşınırken uyar | Also warn before moving the library to a protected folder |  |

**User's choice:** Gerektiğinde sorsun (Önerilen)

---

## Default engines and desktop

### Default engines on a fresh macOS install

| Option | Description | Selected |
|--------|-------------|----------|
| Legacy varsayılanları (Önerilen) | mpv and CEF as on Windows | ✓ |
| macOS'un kendi motorları | AVFoundation and WKWebView |  |
| Karışık | mpv for video/GIF, WKWebView for web |  |

**User's choice:** Free text: "legacy varsayılanları kalabilir. ayrıca C# sürümünde windowsun yerel oynatıcısı falan da vardı ... buna benzer macos için AVFoundation, WKWebView gibi motorlar da yapılabilir ... WKWebView için ne gibi sınırlar olur bunları bilmiyorum şuan."
**Notes:** Reflected back with a list of known WKWebView limits; confirmed with "Onaylıyorum".

### Meaning of 'WebViewLive' on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| İşletim sisteminin web görünümü (Önerilen) | WebViewLive = the OS web view on every OS | ✓ |
| Yeni bir ad | A new engine name for WKWebView |  |

**User's choice:** İşletim sisteminin web görünümü (Önerilen)

### Hide desktop icons

| Option | Description | Selected |
|--------|-------------|----------|
| Sistem ayarı, legacy gibi (Önerilen) | macOS's own setting, saved and restored | ✓ |
| Simgelerin üstüne çiz | Draw the wallpaper above the icons |  |
| Desteklenmiyor | Report unsupported |  |

**User's choice:** Sistem ayarı, legacy gibi (Önerilen)

### Lock screen on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| Sabit resim olarak say (Önerilen) | Still picture through the OS desktop picture | ✓ |
| Desteklenmiyor kalsın | Keep unsupported |  |

**User's choice:** Sabit resim olarak say (Önerilen)

### More questions about engines and desktop?

| Option | Description | Selected |
|--------|-------------|----------|
| Kapansın | Close |  |
| Daha fazla soru | More | ✓ |

**User's choice:** Daha fazla soru (closed at the next check)

### Restoring the previous desktop picture

| Option | Description | Selected |
|--------|-------------|----------|
| Geri yükle, olmuyorsa önceden uyar (Önerilen) | Restore as legacy; warn first when not restorable | ✓ |
| Geri yükle, uyarı yok | Restore silently where possible |  |

**User's choice:** Geri yükle, olmuyorsa önceden uyar (Önerilen)

### "Click wallpaper to reveal desktop"

| Option | Description | Selected |
|--------|-------------|----------|
| Dokunmasın, not göstersin (Önerilen) | Never change it; note + button | ✓ |
| Sucrose değiştirsin | Change it while forwarding is on and restore later |  |

**User's choice:** Dokunmasın, not göstersin (Önerilen)

---

## macOS limits in the Portal

### Application themes on macOS

| Option | Description | Selected |
|--------|-------------|----------|
| Kitaplıkta gri (Önerilen) | Grey cards in the library; hidden in the Store and theme creation | ✓ |
| Her yerde gri | Grey everywhere |  |
| Her yerde gizli | Hidden everywhere |  |

**User's choice:** Kitaplıkta gri (Önerilen)

### Settings macOS cannot honor

| Option | Description | Selected |
|--------|-------------|----------|
| Gri ve gerekçeli (Önerilen) | 03 D-22 rule everywhere | ✓ |
| Yalnızca Windows'a özgü olanlar gizli | Hide Windows-only settings, grey the rest |  |

**User's choice:** Gri ve gerekçeli (Önerilen)

### Window backdrops

| Option | Description | Selected |
|--------|-------------|----------|
| macOS bulanıklığıyla eşle (Önerilen) | Acrylic and Mica as macOS blur, Tabbed disabled | ✓ |
| Kapalı kalsın | Keep 03 D-22 as is |  |

**User's choice:** macOS bulanıklığıyla eşle (Önerilen)

### Dock icon

| Option | Description | Selected |
|--------|-------------|----------|
| Portal açıkken Dock'ta (Önerilen) | Dock and Cmd+Tab only while the Portal is open | ✓ |
| Hiç Dock simgesi yok | Pure menu bar app |  |
| Her zaman Dock'ta | Always in the Dock |  |

**User's choice:** Portal açıkken Dock'ta (Önerilen)

### Menu bar icon

| Option | Description | Selected |
|--------|-------------|----------|
| Tek renkli macOS simgesi (Önerilen) | Monochrome template image | ✓ |
| Renkli logo | Colored logo as on Windows |  |

**User's choice:** Tek renkli macOS simgesi (Önerilen)

### First launch

| Option | Description | Selected |
|--------|-------------|----------|
| Servis ve Portal, önce onay (Önerilen) | Start the service, open the Portal, consent first | ✓ |
| Yalnızca servis | Only the service; consent in a small window |  |

**User's choice:** Servis ve Portal, önce onay (Önerilen)

### Identity names (bundle ID dev.sucrose.Sucrose, data folder ~/Library/Application Support/Sucrose)

| Option | Description | Selected |
|--------|-------------|----------|
| Onaylıyorum | Record both as confirmed | ✓ |
| Değiştirmek istiyorum | Change one |  |

**User's choice:** Onaylıyorum

### Next step

| Option | Description | Selected |
|--------|-------------|----------|
| CONTEXT'e hazırım | Write CONTEXT.md | ✓ |
| Portal'da daha fazla soru | More Portal questions |  |
| Yeni konular keşfedelim | New gray areas |  |

**User's choice:** CONTEXT'e hazırım

---

## Round E: packages, update, uninstall (2027-01-02)

Asked after Round D; what D-02 to D-08, D-44, D-50, D-57 (3) and D-68 (4) had settled was not asked again.

### Sucrose opened outside the Applications folder

| Option | Description | Selected |
|--------|-------------|----------|
| Taşımayı önersin (Önerilen) | A window offers to move the app; after a no it runs without update and start at login | ✓ |
| Yalnızca uyarsın | The user is told to drag it |  |
| Oradan çalışmasın | It says so and ends |  |

**User's choice:** Taşımayı önersin (Önerilen)

### Names of the three packages

| Option | Description | Selected |
|--------|-------------|----------|
| Herkesin anlayacağı ad (Önerilen) | `Sucrose_macOS_Apple_Silicon_…dmg` |  |
| Windows'takiyle aynı kalıp | `Sucrose_Bundle_macOS_arm64_…dmg` | ✓ |

**User's choice:** Windows'takiyle aynı kalıp

### When the signing certificate is made

| Option | Description | Selected |
|--------|-------------|----------|
| E turunun sonunda (Önerilen) | The last run of the round and the real-Mac session use the final signature | ✓ |
| İlk sürümden hemen önce | The real-Mac session runs with a throwaway signature |  |

**User's choice:** E turunun sonunda (Önerilen)

### What Uninstall and Delete Data takes with it

| Option | Description | Selected |
|--------|-------------|----------|
| Verilerle birlikte silinsin (Önerilen) | Permissions and page data go with the data, and stay with Keep Data | ✓ |
| İzinler her durumda silinsin | Permissions always go |  |
| İzinlere dokunulmasın | Only Sucrose's own files |  |

**User's choice:** Verilerle birlikte silinsin (Önerilen)

---

## Claude's Discretion

- Battery saver rule → Low Power Mode; a Portal note when "Allow in the Background" is off (D-19).
- Same wallpaper on every Space; fullscreen rule as legacy; the wallpaper takes no clicks (D-27).
- Cmd shortcuts, macOS window buttons, system font, 25 languages and RTL as on Windows (D-34).
- How the surface, events, bundle layout, IPC protection and menu bar are built.

## Deferred Ideas

- A different wallpaper per Space.
- Apple Developer ID and notarization (D-025).
- A ScreenCaptureKit audio path for macOS 13-14.1, only if the minimum version is lowered.

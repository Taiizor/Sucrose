# What the privacy policy says about a Mac

Status: approved by the maintainer and put into `.github/PRIVACY_POLICY.md` on 2027-01-02 (06-CONTEXT D-68 (3)), with one exception added to its first paragraph, the line in the log, which the text already named further down. The policy is the text that counts; this file keeps its Turkish reading and the source of each sentence.

Place: in the section "The new app (Windows, macOS and Linux)", after "What is sent only when you press a button". The setup shows that whole section on its consent page (`apps/sucrose-setup/src/ui/policy.rs`), so the people on Windows read this part too.

## The text

### What the app reads on a Mac

On a Mac the app reads the following to draw and pause your wallpapers. Sucrose itself does not store any of it, except for the line in its own log that is named below, and sends none of it to us or to anyone else. What is given to a web wallpaper reaches the page you chose, and what that page does with it is up to its maker (Section 6).

- **The sound of your Mac:** only while a wallpaper that reacts to sound is running, and only after you allowed it. The app turns the sound into the heights of 128 bands in memory and gives those to the wallpaper. It does not record the sound.
- **What is playing:** only while a wallpaper asks for it, the title, artist, album and cover of the song or video that your Mac says is playing. They are given to the wallpaper.
- **Key presses:** only when you set the Interaction Method to include the keyboard, and only after you allowed Input Monitoring. While the pointer is over the wallpaper, your key presses are passed to the web wallpaper under it, also those you type in another app. macOS keeps what you type in password fields from the app. Mouse movements and clicks are passed on in the same way and need no permission.
- **Microphone and camera:** only when a web wallpaper asks for them, and only after you allowed it. Your answer to macOS counts for every wallpaper, not for one. The app does not open the microphone or the camera itself.
- **Your running programs:** only while you use the Remote Desktop or Virtualization rule of the Performance page. The app compares the names of your running programs with a list of remote access and virtual machine programs, and looks whether one of these is in use. If one is on the list, its name from the list is written to the app's log on your Mac. While "Play sound only when all applications are silent" is on, the app also looks which programs play sound.
- **The window in front:** only while a rule or an option needs it, which app is in front, and the size and place of the windows, for example to pause wallpapers behind full screen apps. The app never reads the titles of windows. If you allow Accessibility, it also asks the Finder whether the desktop has the focus.

## Anlamı (Türkçe)

- **Giriş:** Uygulama bunları duvar kağıtlarını çizmek ve duraklatmak için okur; günlükteki tek satır dışında kendisi saklamaz ve kimseye göndermez. Bir web duvar kağıdına verilen bilgi, seçtiğin sayfaya ulaşır; sayfanın onunla ne yaptığı yapımcısına bağlıdır.
- **Mac'in sesi:** Yalnızca sese tepki veren bir duvar kağıdı çalışırken ve izin verdiysen. Ses bellekte 128 bandın yüksekliğine çevrilir, kaydedilmez.
- **Çalan parça:** Yalnızca bir duvar kağıdı istediğinde; başlık, sanatçı, albüm ve kapak.
- **Tuş basışları:** Yalnızca Etkileşim Yöntemi klavyeyi içeriyorsa ve “Giriş İzleme” izni verdiysen. İmleç duvar kağıdının üzerindeyken başka bir uygulamada yazdıkların da sayfaya gider; parola alanları gitmez. Fare hareketleri ve tıklamalar da gider, izin gerekmez.
- **Mikrofon ve kamera:** Yalnızca bir web duvar kağıdı isterse ve izin verdiysen. macOS'e verdiğin yanıt bütün duvar kağıtları için geçerlidir.
- **Çalışan programlar:** Yalnızca Uzak Masaüstü veya Sanallaştırma kuralı açıkken. Adlar bir listeyle karşılaştırılır; listedeki biri çalışıyorsa adı Mac'indeki günlüğe yazılır. “Sesi yalnızca tüm uygulamalar sessizken oynat” açıkken hangi programların ses çıkardığına da bakılır.
- **Öndeki pencere:** Yalnızca bir kural ya da seçenek gerektirdiğinde; hangi uygulamanın önde olduğu ve pencerelerin yeri ve boyutu; başlıkları asla. “Erişilebilirlik” izni verdiysen Finder'a masaüstünün odakta olup olmadığı da sorulur.

## Where each sentence comes from

| Part | Source |
|---|---|
| Sound | D-089, D-090; `AudioGate` (`apps/sucrose/src/permissions.rs`) |
| What is playing | D-091; the reader runs only while a page asks for the Audio group |
| Keys and mouse | D-092 |
| Microphone and camera | D-093: every page may ask, one answer of macOS for Sucrose |
| Programs | 06-CONTEXT D-64 (3) to (5), D-094; the silent option: 06-CONTEXT D-64 (2), `the_silent_rule_mutes_while_another_application_plays`; `apps/sucrose/src/signals.rs` logs `remote tool matched` and `virtual app matched` |
| Window in front | `crates/sucrose-platform/src/os_macos/foreground.rs`; D-092 for the Finder |

Left out because the policy already names it for every system: processor, memory, graphics, storage, network and battery values (Section 2.3).

use gpui::SharedString;

use super::{Lang, active};

pub struct SpectrumStrings {
    pub title: SharedString,
    pub about: SharedString,
    pub show: SharedString,
    pub hide: SharedString,
    pub unavailable: SharedString,
    pub modules: SharedString,
    pub tilt: SharedString,
    pub tilt_desc: SharedString,
    pub tilt_off: SharedString,
    pub smoothing: SharedString,
    pub smoothing_desc: SharedString,
    pub smoothing_auto: SharedString,
    pub frame_rate: SharedString,
    pub frame_rate_desc: SharedString,
}

pub fn spectrum_strings() -> &'static SpectrumStrings {
    for_lang(active())
}

fn for_lang(lang: Lang) -> &'static SpectrumStrings {
    match lang {
        Lang::En => &EN,
        Lang::Es => &ES,
        Lang::Zh => &ZH,
        Lang::Pt => &PT,
        Lang::Ru => &RU,
        Lang::Ja => &JA,
        Lang::De => &DE,
        Lang::Fr => &FR,
        Lang::Ko => &KO,
        Lang::It => &IT,
        Lang::Tr => &TR,
        Lang::Pl => &PL,
        Lang::Nl => &NL,
        Lang::Uk => &UK,
        Lang::Vi => &VI,
        Lang::Id => &ID,
        Lang::Th => &TH,
        Lang::Cs => &CS,
        Lang::Sv => &SV,
        Lang::Hi => &HI,
    }
}

static EN: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Meters"),
    about: SharedString::new_static("The meters are drawn along the bottom of Cover view."),
    show: SharedString::new_static("Show meters"),
    hide: SharedString::new_static("Hide meters"),
    unavailable: SharedString::new_static("The meters aren't available while casting to a device"),
    modules: SharedString::new_static("Modules"),
    tilt: SharedString::new_static("Tilt"),
    tilt_desc: SharedString::new_static(
        "Lifts the highs around 1 kHz by this many dB per octave, so a balanced mix looks level. Mixing analyzers use 4.5; Off shows the spectrum as it is.",
    ),
    tilt_off: SharedString::new_static("Off"),
    smoothing: SharedString::new_static("Smoothing"),
    smoothing_desc: SharedString::new_static(
        "How wide a slice of the spectrum each point averages, in octaves.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Frame rate"),
    frame_rate_desc: SharedString::new_static(
        "60 frames per second (recommended) move smoothly. 120 only help on a 120 Hz screen and double the load on the processor and the battery; 30 halve it.",
    ),
};

static RU: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Анализатор звука"),
    about: SharedString::new_static("Спектр рисуется в режиме обложки."),
    show: SharedString::new_static("Показать спектр"),
    hide: SharedString::new_static("Скрыть спектр"),
    unavailable: SharedString::new_static("Спектр недоступен во время трансляции на устройство"),
    modules: SharedString::new_static("Модули"),
    tilt: SharedString::new_static("Наклон"),
    tilt_desc: SharedString::new_static(
        "Поднимает верха вокруг 1 кГц на столько дБ на октаву, чтобы сбалансированный микс выглядел ровным. В анализаторах для сведения ставят 4.5; «Выкл» показывает спектр как есть.",
    ),
    tilt_off: SharedString::new_static("Выкл"),
    smoothing: SharedString::new_static("Сглаживание"),
    smoothing_desc: SharedString::new_static("Какую долю октавы усредняет каждая точка спектра."),
    smoothing_auto: SharedString::new_static("Авто"),
    frame_rate: SharedString::new_static("Частота кадров"),
    frame_rate_desc: SharedString::new_static(
        "60 кадров в секунду (рекомендуется) — плавно. 120 помогают только на экране 120 Гц и вдвое повышают нагрузку на процессор и батарею; 30 — вдвое её снижают.",
    ),
};

static UK: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Аналізатор звуку"),
    about: SharedString::new_static("Спектр малюється в режимі обкладинки."),
    show: SharedString::new_static("Показати спектр"),
    hide: SharedString::new_static("Сховати спектр"),
    unavailable: SharedString::new_static("Спектр недоступний під час трансляції на пристрій"),
    modules: SharedString::new_static("Модулі"),
    tilt: SharedString::new_static("Нахил"),
    tilt_desc: SharedString::new_static(
        "Піднімає верхні частоти навколо 1 кГц на стільки дБ на октаву, щоб збалансований мікс виглядав рівним. В аналізаторах для зведення ставлять 4.5; «Вимк.» показує спектр як є.",
    ),
    tilt_off: SharedString::new_static("Вимк."),
    smoothing: SharedString::new_static("Згладжування"),
    smoothing_desc: SharedString::new_static("Яку частку октави усереднює кожна точка спектра."),
    smoothing_auto: SharedString::new_static("Авто"),
    frame_rate: SharedString::new_static("Частота кадрів"),
    frame_rate_desc: SharedString::new_static(
        "60 кадрів на секунду (рекомендовано) — плавно. 120 допомагають лише на екрані 120 Гц і вдвічі підвищують навантаження на процесор і батарею; 30 — удвічі його знижують.",
    ),
};

static DE: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Spektrumanalysator"),
    about: SharedString::new_static("Das Spektrum erscheint in der Cover-Ansicht."),
    show: SharedString::new_static("Spektrum einblenden"),
    hide: SharedString::new_static("Spektrum ausblenden"),
    unavailable: SharedString::new_static(
        "Das Spektrum ist beim Übertragen auf ein Gerät nicht verfügbar",
    ),
    modules: SharedString::new_static("Module"),
    tilt: SharedString::new_static("Neigung"),
    tilt_desc: SharedString::new_static(
        "Hebt die Höhen um 1 kHz um so viele dB pro Oktave an, dass ein ausgewogener Mix gerade aussieht. Analysatoren fürs Mischen nutzen 4.5; „Aus“ zeigt das Spektrum unverändert.",
    ),
    tilt_off: SharedString::new_static("Aus"),
    smoothing: SharedString::new_static("Glättung"),
    smoothing_desc: SharedString::new_static(
        "Über welchen Ausschnitt des Spektrums jeder Punkt mittelt, in Oktaven.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Bildrate"),
    frame_rate_desc: SharedString::new_static(
        "60 Bilder pro Sekunde (empfohlen) laufen flüssig. 120 helfen nur auf einem 120-Hz-Bildschirm und verdoppeln die Last für Prozessor und Akku; 30 halbieren sie.",
    ),
};

static FR: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analyseur de spectre"),
    about: SharedString::new_static("Le spectre s'affiche dans la vue pochette."),
    show: SharedString::new_static("Afficher le spectre"),
    hide: SharedString::new_static("Masquer le spectre"),
    unavailable: SharedString::new_static(
        "Le spectre n'est pas disponible pendant la diffusion vers un appareil",
    ),
    modules: SharedString::new_static("Modules"),
    tilt: SharedString::new_static("Inclinaison"),
    tilt_desc: SharedString::new_static(
        "Relève les aigus autour de 1 kHz d'autant de dB par octave, pour qu'un mix équilibré paraisse plat. Les analyseurs de mixage utilisent 4.5 ; « Aucune » montre le spectre tel quel.",
    ),
    tilt_off: SharedString::new_static("Aucune"),
    smoothing: SharedString::new_static("Lissage"),
    smoothing_desc: SharedString::new_static(
        "Largeur de la portion du spectre que chaque point moyenne, en octaves.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Fréquence d'images"),
    frame_rate_desc: SharedString::new_static(
        "60 images par seconde (recommandé) sont fluides. 120 ne servent que sur un écran 120 Hz et doublent la charge du processeur et de la batterie ; 30 la divisent par deux.",
    ),
};

static ES: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analizador de espectro"),
    about: SharedString::new_static("El espectro se dibuja en la vista de portada."),
    show: SharedString::new_static("Mostrar espectro"),
    hide: SharedString::new_static("Ocultar espectro"),
    unavailable: SharedString::new_static(
        "El espectro no está disponible mientras se transmite a un dispositivo",
    ),
    modules: SharedString::new_static("Módulos"),
    tilt: SharedString::new_static("Inclinación"),
    tilt_desc: SharedString::new_static(
        "Realza los agudos alrededor de 1 kHz tantos dB por octava para que una mezcla equilibrada se vea plana. Los analizadores de mezcla usan 4.5; «No» muestra el espectro tal cual.",
    ),
    tilt_off: SharedString::new_static("No"),
    smoothing: SharedString::new_static("Suavizado"),
    smoothing_desc: SharedString::new_static(
        "Qué parte del espectro promedia cada punto, en octavas.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Fotogramas por segundo"),
    frame_rate_desc: SharedString::new_static(
        "60 fotogramas por segundo (recomendado) se ven fluidos. 120 solo ayudan en una pantalla de 120 Hz y duplican la carga del procesador y de la batería; 30 la reducen a la mitad.",
    ),
};

static PT: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analisador de espectro"),
    about: SharedString::new_static("O espectro aparece na visualização da capa."),
    show: SharedString::new_static("Mostrar espectro"),
    hide: SharedString::new_static("Ocultar espectro"),
    unavailable: SharedString::new_static(
        "O espectro não fica disponível durante a transmissão para um dispositivo",
    ),
    modules: SharedString::new_static("Módulos"),
    tilt: SharedString::new_static("Inclinação"),
    tilt_desc: SharedString::new_static(
        "Realça os agudos em torno de 1 kHz em tantos dB por oitava, para que uma mixagem equilibrada pareça plana. Analisadores de mixagem usam 4.5; \"Não\" mostra o espectro como ele é.",
    ),
    tilt_off: SharedString::new_static("Não"),
    smoothing: SharedString::new_static("Suavização"),
    smoothing_desc: SharedString::new_static(
        "Que parte do espectro cada ponto calcula a média, em oitavas.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Taxa de quadros"),
    frame_rate_desc: SharedString::new_static(
        "60 quadros por segundo (recomendado) são fluidos. 120 só ajudam numa tela de 120 Hz e dobram a carga no processador e na bateria; 30 a reduzem pela metade.",
    ),
};

static IT: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analizzatore di spettro"),
    about: SharedString::new_static("Lo spettro viene disegnato nella vista copertina."),
    show: SharedString::new_static("Mostra lo spettro"),
    hide: SharedString::new_static("Nascondi lo spettro"),
    unavailable: SharedString::new_static(
        "Lo spettro non è disponibile durante la trasmissione a un dispositivo",
    ),
    modules: SharedString::new_static("Moduli"),
    tilt: SharedString::new_static("Inclinazione"),
    tilt_desc: SharedString::new_static(
        "Alza gli acuti intorno a 1 kHz di tanti dB per ottava, così un mix equilibrato appare piatto. Gli analizzatori da mixaggio usano 4.5; «No» mostra lo spettro così com'è.",
    ),
    tilt_off: SharedString::new_static("No"),
    smoothing: SharedString::new_static("Smussatura"),
    smoothing_desc: SharedString::new_static(
        "Quanta parte dello spettro media ogni punto, in ottave.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Frequenza dei fotogrammi"),
    frame_rate_desc: SharedString::new_static(
        "60 fotogrammi al secondo (consigliato) sono fluidi. 120 servono solo su uno schermo a 120 Hz e raddoppiano il carico su processore e batteria; 30 lo dimezzano.",
    ),
};

static NL: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Spectrumanalyse"),
    about: SharedString::new_static("Het spectrum verschijnt in de hoesweergave."),
    show: SharedString::new_static("Spectrum tonen"),
    hide: SharedString::new_static("Spectrum verbergen"),
    unavailable: SharedString::new_static(
        "Het spectrum is niet beschikbaar tijdens casten naar een apparaat",
    ),
    modules: SharedString::new_static("Modules"),
    tilt: SharedString::new_static("Helling"),
    tilt_desc: SharedString::new_static(
        "Tilt de hoge tonen rond 1 kHz zoveel dB per octaaf op dat een gebalanceerde mix vlak oogt. Analysers voor mixen gebruiken 4.5; ‘Uit’ toont het spectrum zoals het is.",
    ),
    tilt_off: SharedString::new_static("Uit"),
    smoothing: SharedString::new_static("Afvlakking"),
    smoothing_desc: SharedString::new_static(
        "Hoe breed het stuk spectrum is waarover elk punt middelt, in octaven.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Beeldsnelheid"),
    frame_rate_desc: SharedString::new_static(
        "60 beelden per seconde (aanbevolen) lopen vloeiend. 120 helpen alleen op een 120Hz-scherm en verdubbelen de belasting van processor en batterij; 30 halveren die.",
    ),
};

static SV: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Spektrumanalys"),
    about: SharedString::new_static("Spektrumet visas i omslagsvyn."),
    show: SharedString::new_static("Visa spektrum"),
    hide: SharedString::new_static("Dölj spektrum"),
    unavailable: SharedString::new_static(
        "Spektrumet är inte tillgängligt när du castar till en enhet",
    ),
    modules: SharedString::new_static("Moduler"),
    tilt: SharedString::new_static("Lutning"),
    tilt_desc: SharedString::new_static(
        "Lyfter diskanten runt 1 kHz med så många dB per oktav att en balanserad mix ser jämn ut. Analysatorer för mixning använder 4.5; ”Av” visar spektrumet som det är.",
    ),
    tilt_off: SharedString::new_static("Av"),
    smoothing: SharedString::new_static("Utjämning"),
    smoothing_desc: SharedString::new_static(
        "Hur bred del av spektrumet varje punkt tar medelvärdet av, i oktaver.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Bildfrekvens"),
    frame_rate_desc: SharedString::new_static(
        "60 bilder per sekund (rekommenderas) är mjukt. 120 hjälper bara på en 120 Hz-skärm och fördubblar belastningen på processorn och batteriet; 30 halverar den.",
    ),
};

static PL: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analizator widma"),
    about: SharedString::new_static("Widmo jest rysowane w widoku okładki."),
    show: SharedString::new_static("Pokaż widmo"),
    hide: SharedString::new_static("Ukryj widmo"),
    unavailable: SharedString::new_static(
        "Widmo jest niedostępne podczas przesyłania na urządzenie",
    ),
    modules: SharedString::new_static("Moduły"),
    tilt: SharedString::new_static("Nachylenie"),
    tilt_desc: SharedString::new_static(
        "Podnosi wysokie tony wokół 1 kHz o tyle dB na oktawę, by zrównoważony miks wyglądał płasko. Analizatory do miksu używają 4.5; „Wył.” pokazuje widmo bez zmian.",
    ),
    tilt_off: SharedString::new_static("Wył."),
    smoothing: SharedString::new_static("Wygładzanie"),
    smoothing_desc: SharedString::new_static(
        "Jak szeroki fragment widma uśrednia każdy punkt, w oktawach.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Liczba klatek"),
    frame_rate_desc: SharedString::new_static(
        "60 klatek na sekundę (zalecane) jest płynne. 120 pomaga tylko na ekranie 120 Hz i podwaja obciążenie procesora i baterii; 30 zmniejsza je o połowę.",
    ),
};

static CS: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Analyzátor spektra"),
    about: SharedString::new_static("Spektrum se kreslí v zobrazení obalu."),
    show: SharedString::new_static("Zobrazit spektrum"),
    hide: SharedString::new_static("Skrýt spektrum"),
    unavailable: SharedString::new_static("Spektrum není dostupné při přenosu do zařízení"),
    modules: SharedString::new_static("Moduly"),
    tilt: SharedString::new_static("Sklon"),
    tilt_desc: SharedString::new_static(
        "Zvedne výšky kolem 1 kHz o tolik dB na oktávu, aby vyvážený mix vypadal rovně. Analyzátory pro mix používají 4.5; „Vyp.“ ukáže spektrum tak, jak je.",
    ),
    tilt_off: SharedString::new_static("Vyp."),
    smoothing: SharedString::new_static("Vyhlazení"),
    smoothing_desc: SharedString::new_static(
        "Jak širokou část spektra každý bod průměruje, v oktávách.",
    ),
    smoothing_auto: SharedString::new_static("Auto"),
    frame_rate: SharedString::new_static("Snímková frekvence"),
    frame_rate_desc: SharedString::new_static(
        "60 snímků za sekundu (doporučeno) je plynulých. 120 pomůže jen na displeji 120 Hz a zdvojnásobí zátěž procesoru a baterie; 30 ji sníží na polovinu.",
    ),
};

static TR: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Spektrum analizörü"),
    about: SharedString::new_static("Spektrum kapak görünümünde çizilir."),
    show: SharedString::new_static("Spektrumu göster"),
    hide: SharedString::new_static("Spektrumu gizle"),
    unavailable: SharedString::new_static("Bir cihaza yayın yapılırken spektrum kullanılamaz"),
    modules: SharedString::new_static("Modüller"),
    tilt: SharedString::new_static("Eğim"),
    tilt_desc: SharedString::new_static(
        "Dengeli bir miks düz görünsün diye 1 kHz çevresinde tizleri oktav başına bu kadar dB yükseltir. Miks analizörleri 4.5 kullanır; \"Kapalı\" spektrumu olduğu gibi gösterir.",
    ),
    tilt_off: SharedString::new_static("Kapalı"),
    smoothing: SharedString::new_static("Yumuşatma"),
    smoothing_desc: SharedString::new_static(
        "Her noktanın spektrumun ne kadar geniş bir bölümünün ortalamasını aldığı, oktav cinsinden.",
    ),
    smoothing_auto: SharedString::new_static("Otomatik"),
    frame_rate: SharedString::new_static("Kare hızı"),
    frame_rate_desc: SharedString::new_static(
        "Saniyede 60 kare (önerilen) akıcıdır. 120 kare yalnızca 120 Hz ekranda fark yaratır ve işlemci ile pil yükünü ikiye katlar; 30 kare bu yükü yarıya indirir.",
    ),
};

static ZH: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("频谱分析"),
    about: SharedString::new_static("频谱显示在封面视图中。"),
    show: SharedString::new_static("显示频谱"),
    hide: SharedString::new_static("隐藏频谱"),
    unavailable: SharedString::new_static("投放到设备时无法显示频谱"),
    modules: SharedString::new_static("模块"),
    tilt: SharedString::new_static("倾斜"),
    tilt_desc: SharedString::new_static(
        "以 1 kHz 为中心，每倍频程把高频抬高这么多 dB，让均衡的混音看起来是平的。混音用的分析仪采用 4.5；“关”按原样显示频谱。",
    ),
    tilt_off: SharedString::new_static("关"),
    smoothing: SharedString::new_static("平滑"),
    smoothing_desc: SharedString::new_static("每个点对多宽的一段频谱取平均，以倍频程计。"),
    smoothing_auto: SharedString::new_static("自动"),
    frame_rate: SharedString::new_static("帧率"),
    frame_rate_desc: SharedString::new_static(
        "每秒 60 帧（推荐）已足够流畅。120 帧只在 120 Hz 屏幕上有效，并会让处理器和电池的负担翻倍；30 帧可将负担减半。",
    ),
};

static JA: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("スペクトラムアナライザー"),
    about: SharedString::new_static("スペクトラムはカバー表示に描かれます。"),
    show: SharedString::new_static("スペクトラムを表示"),
    hide: SharedString::new_static("スペクトラムを隠す"),
    unavailable: SharedString::new_static("デバイスへのキャスト中はスペクトラムを表示できません"),
    modules: SharedString::new_static("モジュール"),
    tilt: SharedString::new_static("傾き"),
    tilt_desc: SharedString::new_static(
        "1 kHz を中心に、高域を 1 オクターブあたりこの dB だけ持ち上げ、バランスの取れたミックスが平らに見えるようにします。ミックス用のアナライザーは 4.5 を使います。「オフ」はスペクトラムをそのまま表示します。",
    ),
    tilt_off: SharedString::new_static("オフ"),
    smoothing: SharedString::new_static("スムージング"),
    smoothing_desc: SharedString::new_static(
        "各点がスペクトラムのどれだけの幅を平均するか（オクターブ単位）。",
    ),
    smoothing_auto: SharedString::new_static("自動"),
    frame_rate: SharedString::new_static("フレームレート"),
    frame_rate_desc: SharedString::new_static(
        "毎秒 60 フレーム（推奨）で十分滑らかです。120 フレームは 120 Hz の画面でのみ効果があり、プロセッサとバッテリーへの負荷が倍になります。30 フレームでは負荷が半分になります。",
    ),
};

static KO: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("스펙트럼 분석기"),
    about: SharedString::new_static("스펙트럼은 커버 보기에 그려집니다."),
    show: SharedString::new_static("스펙트럼 보기"),
    hide: SharedString::new_static("스펙트럼 숨기기"),
    unavailable: SharedString::new_static("기기로 캐스팅하는 동안에는 스펙트럼을 볼 수 없습니다"),
    modules: SharedString::new_static("모듈"),
    tilt: SharedString::new_static("기울기"),
    tilt_desc: SharedString::new_static(
        "1 kHz를 중심으로 옥타브당 이만큼 dB씩 고음을 올려, 균형 잡힌 믹스가 평평하게 보이도록 합니다. 믹싱용 분석기는 4.5를 씁니다. '끔'은 스펙트럼을 그대로 보여 줍니다.",
    ),
    tilt_off: SharedString::new_static("끔"),
    smoothing: SharedString::new_static("스무딩"),
    smoothing_desc: SharedString::new_static(
        "각 점이 스펙트럼을 얼마나 넓게 평균하는지(옥타브 단위).",
    ),
    smoothing_auto: SharedString::new_static("자동"),
    frame_rate: SharedString::new_static("프레임 속도"),
    frame_rate_desc: SharedString::new_static(
        "초당 60프레임(권장)이면 충분히 부드럽습니다. 120프레임은 120Hz 화면에서만 효과가 있고 프로세서와 배터리 부담이 두 배가 되며, 30프레임은 부담을 절반으로 줄입니다.",
    ),
};

static VI: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Phân tích phổ"),
    about: SharedString::new_static("Phổ được vẽ trong chế độ xem bìa."),
    show: SharedString::new_static("Hiện phổ"),
    hide: SharedString::new_static("Ẩn phổ"),
    unavailable: SharedString::new_static("Không thể xem phổ khi đang truyền tới thiết bị"),
    modules: SharedString::new_static("Mô-đun"),
    tilt: SharedString::new_static("Độ nghiêng"),
    tilt_desc: SharedString::new_static(
        "Nâng dải cao quanh 1 kHz thêm chừng ấy dB mỗi quãng tám để một bản mix cân bằng trông phẳng. Các bộ phân tích dùng khi mix chọn 4.5; \"Tắt\" hiện phổ đúng như nó là.",
    ),
    tilt_off: SharedString::new_static("Tắt"),
    smoothing: SharedString::new_static("Làm mượt"),
    smoothing_desc: SharedString::new_static(
        "Mỗi điểm lấy trung bình trên một đoạn phổ rộng bao nhiêu, tính bằng quãng tám.",
    ),
    smoothing_auto: SharedString::new_static("Tự động"),
    frame_rate: SharedString::new_static("Tốc độ khung hình"),
    frame_rate_desc: SharedString::new_static(
        "60 khung hình mỗi giây (khuyến nghị) đã mượt. 120 chỉ có ích trên màn hình 120 Hz và tăng gấp đôi tải cho bộ xử lý và pin; 30 giảm tải đi một nửa.",
    ),
};

static ID: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("Penganalisis spektrum"),
    about: SharedString::new_static("Spektrum digambar di tampilan sampul."),
    show: SharedString::new_static("Tampilkan spektrum"),
    hide: SharedString::new_static("Sembunyikan spektrum"),
    unavailable: SharedString::new_static("Spektrum tidak tersedia selama transmisi ke perangkat"),
    modules: SharedString::new_static("Modul"),
    tilt: SharedString::new_static("Kemiringan"),
    tilt_desc: SharedString::new_static(
        "Menaikkan frekuensi tinggi di sekitar 1 kHz sebanyak ini dB per oktaf agar mix yang seimbang tampak datar. Penganalisis untuk mixing memakai 4.5; \"Mati\" menampilkan spektrum apa adanya.",
    ),
    tilt_off: SharedString::new_static("Mati"),
    smoothing: SharedString::new_static("Penghalusan"),
    smoothing_desc: SharedString::new_static(
        "Seberapa lebar bagian spektrum yang dirata-rata oleh setiap titik, dalam oktaf.",
    ),
    smoothing_auto: SharedString::new_static("Otomatis"),
    frame_rate: SharedString::new_static("Laju bingkai"),
    frame_rate_desc: SharedString::new_static(
        "60 bingkai per detik (disarankan) sudah mulus. 120 hanya berguna di layar 120 Hz dan menggandakan beban prosesor dan baterai; 30 memangkasnya hingga separuh.",
    ),
};

static TH: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("ตัววิเคราะห์สเปกตรัม"),
    about: SharedString::new_static("สเปกตรัมแสดงในมุมมองปก"),
    show: SharedString::new_static("แสดงสเปกตรัม"),
    hide: SharedString::new_static("ซ่อนสเปกตรัม"),
    unavailable: SharedString::new_static("ไม่สามารถแสดงสเปกตรัมขณะส่งไปยังอุปกรณ์"),
    modules: SharedString::new_static("โมดูล"),
    tilt: SharedString::new_static("ความเอียง"),
    tilt_desc: SharedString::new_static(
        "ยกเสียงแหลมรอบ 1 kHz ขึ้นตามจำนวน dB ต่ออ็อกเทฟนี้ เพื่อให้มิกซ์ที่สมดุลดูเรียบ ตัววิเคราะห์สำหรับมิกซ์ใช้ 4.5 ส่วน \"ปิด\" แสดงสเปกตรัมตามจริง",
    ),
    tilt_off: SharedString::new_static("ปิด"),
    smoothing: SharedString::new_static("การปรับเรียบ"),
    smoothing_desc: SharedString::new_static(
        "แต่ละจุดเฉลี่ยสเปกตรัมกว้างเท่าใด หน่วยเป็นอ็อกเทฟ \"อัตโนมัติ\" ใช้ 1/3 สำหรับ \"บนปก\" และ \"เงา\" และ 1/6 สำหรับ \"โซน\" และ \"ตัววิเคราะห์\"",
    ),
    smoothing_auto: SharedString::new_static("อัตโนมัติ"),
    frame_rate: SharedString::new_static("อัตราเฟรม"),
    frame_rate_desc: SharedString::new_static(
        "60 เฟรมต่อวินาที (แนะนำ) ลื่นไหลอยู่แล้ว 120 เฟรมช่วยได้เฉพาะบนจอ 120 Hz และเพิ่มภาระของโปรเซสเซอร์และแบตเตอรี่เป็นสองเท่า ส่วน 30 เฟรมลดภาระลงครึ่งหนึ่ง",
    ),
};

static HI: SpectrumStrings = SpectrumStrings {
    title: SharedString::new_static("स्पेक्ट्रम विश्लेषक"),
    about: SharedString::new_static("स्पेक्ट्रम कवर दृश्य में बनता है।"),
    show: SharedString::new_static("स्पेक्ट्रम दिखाएँ"),
    hide: SharedString::new_static("स्पेक्ट्रम छिपाएँ"),
    unavailable: SharedString::new_static("किसी डिवाइस पर कास्ट करते समय स्पेक्ट्रम उपलब्ध नहीं है"),
    modules: SharedString::new_static("मॉड्यूल"),
    tilt: SharedString::new_static("झुकाव"),
    tilt_desc: SharedString::new_static(
        "1 kHz के आसपास ऊँची आवृत्तियों को प्रति ऑक्टेव इतने dB उठाता है कि संतुलित मिक्स सपाट दिखे। मिक्सिंग वाले विश्लेषक 4.5 इस्तेमाल करते हैं; \"बंद\" स्पेक्ट्रम को जैसा है वैसा दिखाता है।",
    ),
    tilt_off: SharedString::new_static("बंद"),
    smoothing: SharedString::new_static("स्मूदिंग"),
    smoothing_desc: SharedString::new_static("हर बिंदु स्पेक्ट्रम के कितने चौड़े हिस्से का औसत लेता है, ऑक्टेव में।"),
    smoothing_auto: SharedString::new_static("स्वतः"),
    frame_rate: SharedString::new_static("फ़्रेम दर"),
    frame_rate_desc: SharedString::new_static(
        "60 फ़्रेम प्रति सेकंड (अनुशंसित) सहज हैं। 120 सिर्फ़ 120 Hz स्क्रीन पर फ़र्क लाते हैं और प्रोसेसर व बैटरी पर भार दोगुना कर देते हैं; 30 भार आधा कर देते हैं।",
    ),
};

# Machine-generated translation; pending human review.
# quantlinks control plane UI catalog (ar)
app-title = لوحة تحكم quantlinks
skip-content = انتقل إلى المحتوى الرئيسي
nav-label = التنقل الرئيسي
nav-overview = نظرة عامة
nav-connect = الاتصال
nav-peers-requests = الأقران والطلبات
nav-transfers = النقل
nav-sites = المواقع
nav-media = الوسائط
nav-plugins = الإضافات
nav-network = الشبكة
nav-policy = السياسة
nav-resilience = المرونة
nav-diagnostics = التشخيص
nav-settings = الإعدادات
nav-docs = الوثائق
locale-label = اللغة
locale-en = English
locale-fr = Français
locale-zh-CN = 简体中文
locale-ar = العربية
locale-es = Español
locale-pseudo = لغة زائفة
locale-changed = تم تغيير اللغة.
help-link-aria = افتح المساعدة لـ { $control }
loading = جارٍ تحميل بيانات لوحة التحكم…
refresh = تحديث
refreshed = تم تحديث الحالة.
confirm-required = يلزم تأكيد قبل هذا الإجراء.
yes = نعم
no = لا
compliant = ممتثل
non-compliant = غير ممتثل
contact-window-active = نشطة
contact-window-closed = مغلقة
footer-renderer-boundary = العارض عميل بلا صلاحيات: لا يحتفظ بمفاتيح، وتجري كل الاستدعاءات عبر واجهة net-api المحلية.
footer-build = الإصدار { $version } · وثائق مدمجة ومؤرخة
connection-status-aria = حالة الاتصال: { $state }
connection-direct = مباشر
connection-relay = عبر مرحّل
connection-degraded = متدهور
connection-blocked = محجوب
overview-title = نظرة عامة
overview-intro = دور العقدة والإعداد المسبق النشط وحالة الحزمة وقياسات المسارات المباشرة من واجهة الإدارة المحلية.
overview-status-card = حالة العقدة
overview-role = الدور
overview-preset = الإعداد المسبق النشط
overview-generation = جيل الإعدادات
overview-envelope = النطاق
overview-connection = الاتصال
overview-peers = الأقران
active-peers = { $count ->
    [zero] لا أقران نشطون
    [one] { $count } قرين نشط
    [two] { $count } قرينان نشطان
    [few] { $count } أقران نشطون
    [many] { $count } قرينًا نشطًا
   *[other] { $count } قرين نشط
}
overview-queue = عمق الطابور
overview-airtime = استخدام زمن البث
overview-suite = الحزمة
overview-contact-window = نافذة الاتصال
overview-duty-cycle = حالة دورة العمل: { $state }.
overview-paths = معدل النقل وزمن الذهاب والإياب لكل مسار
overview-paths-caption = مسارات الأقران النشطة
overview-no-paths = لم تُلاحظ أحداث مسار للأقران بعد.
overview-peer = القرين
overview-path = المسار
overview-kind = النوع
overview-rtt = زمن الذهاب والإياب
overview-throughput = معدل النقل
connect-title = الاتصال
connect-description = اختر إعدادًا مسبقًا للنية. يوضح كل إعداد ما يحميه وما يكشفه قبل تخطيط الإعدادات.
connect-preset-label = الإعداد المسبق
connect-presets-card = إعدادات النية المسبقة
connect-preset-fast-transfer = نقل سريع
connect-preset-private-browse = تصفح خاص
connect-preset-anonymous = مجهول
connect-preset-lan-mesh = شبكة محلية
connect-preset-field = ميداني
connect-preset-deep-space = فضاء عميق
connect-protection-fast-transfer = يعظم معدل النقل عبر QUIC المباشر ومتعدد المسارات مع كشف عناوين الأقران المباشرين.
connect-protection-private-browse = يعزل حركة الشبكة المتراكبة عن DNS العام ويمررها عبر أقران موثوقين.
connect-protection-anonymous = يمرر الحركة عبر حراس متراكبين لتقليل الارتباط بواسطة المراقبين؛ معدل النقل أقل عمدًا.
connect-protection-lan-mesh = يبقي الحركة داخل شبكة الوصلة المحلية للأجهزة القريبة دون اكتشاف عام.
connect-protection-field = يختار مستوى حزم E0 وسلوك المرحّل المقيّد؛ الوسائط الحية وVPN عبر TUN غير متاحة.
connect-protection-deep-space = يختار نوافذ اتصال غير متزامنة وتسليم الفضاء العميق؛ لا تتوفر وسائط ثنائية الاتجاه.
connect-select-preset = اختر الإعداد المسبق { $preset }
connect-preset-changed = تم ضبط معاينة الإعداد المسبق على { $preset }.
peers-title = الأقران والطلبات
peers-intro = تظهر تفويضات القدرات المعلقة كمعاينات تأثير مع سلسلة المصدر وإلغاء محدود النطاق.
peers-summary-card = ملخص الأقران
requests-title = الواردات المعلقة للتفويض
requests-intro = راجع التأثير وسلسلة المصدر والنطاق قبل منح الصلاحية. لا تكشف مراجعة الطلب أي رمز أولي.
requests-empty = لا توجد طلبات تفويض معلقة.
delegation-count = { $count ->
    [zero] لا تفويضات معلقة
    [one] تفويض واحد معلق
    [two] تفويضان معلقان
    [few] { $count } تفويضات معلقة
    [many] { $count } تفويضًا معلقًا
   *[other] { $count } تفويض معلق
}
delegation-card-label = طلب تفويض من { $requester }
granted-by = { $name } { $gender ->
    [masculine] (هو)
    [feminine] (هي)
   *[other] (هم)
}
delegation-effect-preview = معاينة التأثير
delegation-effect-read-files = يمكنه قراءة { $resource } حتى { $expires }.
delegation-effect-send-media = يمكنه إرسال واستقبال { $resource } حتى { $expires }.
delegation-effect-write-site = يمكنه نشر تحديثات على { $resource } حتى { $expires }.
expires-relative = ينتهي { $relative }.
delegation-provenance = سلسلة المصدر
provenance-root = جلسة الجذر: { $signer }
provenance-device = تفويض الجهاز: { $signer }
provenance-plugin = طلب الإضافة: { $signer }
delegation-scopes = قدرات محدودة النطاق
delegation-no-raw = لا تظهر الرموز الأولية ولا مواد المفاتيح هنا أبدًا.
request-developer-disclosure = إفصاح للمطورين (الترميزات وCID)
request-encoding = الترميز
request-cid = CID
request-byte-range = نطاق البايتات
delegation-revoke = إلغاء هذا التفويض
delegation-revoke-aria = إلغاء التفويض الخاص بـ { $requester }
delegation-revoked-status = أُلغي التفويض؛ يُحظر أي استخدام مستقبلي فورًا.
delegation-revoked-count = { $count ->
    [zero] لم يُلغَ أي تفويض في هذه الجلسة.
    [one] أُلغي تفويض واحد في هذه الجلسة.
    [two] أُلغي تفويضان في هذه الجلسة.
    [few] أُلغي { $count } تفويضات في هذه الجلسة.
    [many] أُلغي { $count } تفويضًا في هذه الجلسة.
   *[other] أُلغي { $count } تفويض في هذه الجلسة.
}
transfers-title = النقل
workloads-title = أعباء العمل
workloads-caption = أعباء العمل الخاضعة للإشراف
workloads-empty = لا توجد أعباء عمل من هذا النوع.
workload-id = المعرف
workload-kind = النوع
workload-state = الحالة
workload-cause = السبب النهائي
workload-restarts = مرات إعادة التشغيل
sites-title = المواقع
sites-config-card = مصدر إعدادات المواقع
media-title = الوسائط
media-sessions-card = جلسات الوسائط
media-sessions-caption = جلسات الوسائط الملاحظة
media-session = الجلسة
media-kind = النوع
media-state = الحالة
media-bitrate = معدل البتات (bps)
plugins-title = الإضافات
plugins-accounting-card = نطاق رمز الإضافة ومحاسبة الموارد
plugins-accounting-intro = تعمل كل إضافة برمز محدود النطاق مع محاسبة صريحة للوقود والذاكرة والقرص.
plugins-accounting-caption = محاسبة الإضافات
plugin-token-scope = نطاق الرمز
plugin-memory = الذاكرة
plugin-disk = القرص
plugin-fuel = { $fuel } وقود
plugin-scope-read = للقراءة فقط
network-title = الشبكة
network-config-card = مفاتيح الشبكة والتوجيه والمحلل وVPN الفعالة
network-config-caption = إعدادات الشبكة مع المصدر
network-kill-switch-card = مفتاح الإيقاف
network-kill-switch = مفتاح الإيقاف
network-kill-switch-explainer = يرتبط مفتاح الإيقاف بحيوية النفق ويصلح حالة الجدار الناري عند إعادة الاتصال.
network-kill-switch-on = تم تمكين مفتاح الإيقاف في هذا المقترح.
network-kill-switch-off = تم تعطيل مفتاح الإيقاف في هذا المقترح.
network-plan-card = تخطيط الإعدادات وتطبيقها
network-plan-diff = رقعة TOML المطلوبة
network-plan-button = تخطيط الإعدادات
network-plan-ready = خطة الإعدادات جاهزة للمراجعة.
network-plan-missing = خطط لتغيير الإعدادات قبل تطبيقه.
network-plan-generations = الجيل
network-plan-airtime = زمن البث المتوقع
network-airtime-ms = { $value } مللي ثانية
network-plan-torn-sessions = الجلسات المزالة
network-plan-torn-tunnels = الأنفاق المزالة
network-plan-envelopes = النطاقات المتأثرة
network-plan-suite = آثار الحزمة
network-plan-contact = آثار خطة الاتصال
network-plan-changes = تغييرات إعدادات مصنفة
network-plan-class = الفئة
network-plan-kind = النوع
network-plan-old = القيمة السابقة
network-plan-new = القيمة الجديدة
network-confirm-apply = راجعت الخطة وأؤكد تطبيقها.
network-apply-button = تطبيق الإعدادات
network-applied = طُبقت الإعدادات عند الجيل { $generation }.
operation-latest-card = أحدث عملية
operation-id = العملية
operation-kind = النوع
operation-state = الحالة
operation-progress = التقدم
policy-title = السياسة
policy-intro = مصدر حزمة السياسة الفعالة وحالة الحزمة التشفيرية.
policy-suite-card = حالة الحزمة
crypto-suite-id = معرف الحزمة
crypto-suite-state = حالة الحزمة
policy-provenance = مصدر السياسة
policy-config-card = إدخالات إعدادات السياسة
policy-config-caption = مفاتيح السياسة مع المصدر
resilience-title = المرونة
resilience-intro = وضع التسليم وخطة الاتصال وتقديرات التسليم على الروابط المقيّدة.
resilience-config-card = إعدادات المرونة وخطة الاتصال
resilience-config-caption = مفاتيح المرونة مع المصدر
resilience-estimates-card = تقديرات التسليم
resilience-delivery-caption = تقديرات تسليم النقل
resilience-eta = التسليم المتوقع
resilience-no-estimates = لا توجد تقديرات نقل متاحة.
resilience-contact-card = حالة خطة الاتصال
resilience-contact-window = نافذة الاتصال
diagnostics-title = التشخيص
diagnostics-intro = افحص أحداث qlog وتحقق من ميزانية الوصلة وشغّل اختبار التسرب وراجع حزمة دعم منقّحة واستخدم إصلاح doctor.
diagnostics-qlog = عارض qlog
diagnostics-qlog-caption = ذيل سجل محدود
diagnostics-sequence = التسلسل
diagnostics-time = الوقت
diagnostics-level = المستوى
diagnostics-message = الرسالة
diagnostics-link-budget = ميزانية الوصلة
diagnostics-link-budget-caption = ميزانية الوصلة ومفاتيح المرونة
diagnostics-airtime = زمن البث
diagnostics-duty-cycle = دورة العمل
diagnostics-leak-test = اختبار تسرب المحلل
diagnostics-run-leak-test = تشغيل اختبار التسرب
diagnostics-leak-not-run = لم يُشغّل اختبار التسرب في هذه الجلسة.
diagnostics-leak-clean = نجح اختبار التسرب: حركة المحلل محتواة.
diagnostics-support-bundle = مراجعة حزمة الدعم
diagnostics-redacted = منقّح افتراضيًا: مواد المفاتيح والرموز والحمولات النصية وعناوين الأقران.
diagnostics-review-bundle = راجعت حزمة الدعم المنقّحة قبل التصدير.
diagnostics-doctor = Doctor
diagnostics-doctor-inspect = فحص حالة الشبكة
diagnostics-doctor-repair = إصلاح حالة الشبكة
diagnostics-confirm-repair = أؤكد أن إصلاح doctor قد يعدّل حالة شبكة المضيف.
diagnostics-doctor-ready = تم تحديث نتيجة doctor.
diagnostics-doctor-not-run = لم يُشغّل doctor في هذه الجلسة.
diagnostics-healthy = سليم
diagnostics-restored = مستعاد من السجل
diagnostics-restored-generation = الجيل المستعاد
diagnostics-orphan-routes = المسارات اليتيمة المزالة
settings-title = الإعدادات
settings-intro = إعدادات مولدة من المخطط مع سلسلة المصدر الكاملة من القيم المترجمة إلى تجاوزات الجلسة.
settings-schema-form = نموذج إعدادات مولّد من المخطط
settings-save-preview = تجهيز معاينة الإعدادات
settings-saved-preview = تم تجهيز معاينة الإعدادات؛ استخدم تخطيط/تطبيق في الشبكة لتطبيق التغييرات.
settings-provenance = سلسلة المصدر
settings-provenance-caption = مصدر القيمة
settings-value = القيمة الفعالة
settings-key = المفتاح
settings-all-provenance = مصدر جميع المفاتيح الفعالة
settings-all-caption = شرح الإعدادات الكامل
settings-no-provenance = لا توجد قيمة فعالة متاحة لهذا المفتاح.
docs-title = الوثائق
docs-version = وثائق مثبتة للإصدار { $version }.
docs-toc-label = أقسام الوثائق
docs-intro = وثائق مدمجة ومؤرخة عند مراسي مثبتة للإصدار.
docs-pinned-anchor = عرض المرساة المثبتة: { $anchor }

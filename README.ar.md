<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>ضغط وتحويل سريع وبدون إنترنت للفيديو والصور والصوت</strong><br />
  <em>Fast, offline video, image &amp; audio compressor and converter</em>
</p>

<p align="center">
  <a href="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml"><img src="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/SamRonin/dropshrink/releases"><img src="https://img.shields.io/github/v/release/SamRonin/dropshrink" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2dd4bf" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2dd4bf" alt="Platforms" />
</p>

<p align="center">
  <a href="README.md">فارسی</a> ·
  <a href="README.en.md">English</a> ·
  <strong>العربية</strong> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

<div dir="rtl">

**DropShrink** تطبيق سريع وخفيف يعمل **بدون إنترنت بنسبة ١٠٠٪** على **ويندوز وماك ولينكس وأندرويد**. اضغط أو حوّل مقاطع الفيديو والصور والملفات الصوتية خلال ثوانٍ — دون رفع أي ملف ودون حسابات أو تتبّع.

## أبرز المزايا

- **خصوصية كاملة وبدون إنترنت:** تتم كل العمليات محلياً عبر محرك **FFmpeg** المدمج والمحسّن للحجم.
- **ضغط وتحويل الصيغ الشائعة:** فيديو (`MP4`، `MKV`، `MOV`، `WebM`، `AVI`، `WMV`، `FLV`، `3GP`…)، صور (`JPG`، `PNG`، `WebP`، `GIF`، `TIFF`، `BMP`، `AVIF`، `HEIC`…) وصوت (`MP3`، `M4A`، `AAC`، `OGG`، `Opus`، `FLAC`، `WAV`، `WMA`، `AC3`، `AIFF`) — مع تحويل الفيديو إلى GIF واستخراج الصوت.
- **الوضع البسيط والمتقدم:** اختر بين «متوازن»، «حجم أصغر» و«جودة أعلى» بنقرة واحدة، أو فعّل الوضع المتقدم للتحكم في الجودة والحجم المستهدف وتغيير الأبعاد والمرمّزات.
- **تسريع العتاد:** دعم `NVENC` و`QSV` و`VAAPI` و`VideoToolbox` و`MediaCodec` على أندرويد مع الرجوع التلقائي للمعالج (CPU).
- **معاينة ومقارنة:** شريط قبل/بعد ومقارنة جنباً إلى جنب مع تشغيل متزامن للفيديو ومقارنة صوتية A/B.
- **تجربة سلسة على الهاتف والحاسوب:** حركة بداية احترافية، مظهر داكن/فاتح/النظام، حفظ تلقائي في مجلد `DropShrink`، إشعارات مباشرة على أندرويد واستمرار المعالجة في الخلفية.
- **تحديث آمن داخل التطبيق:** ملخص تغييرات منسّق بـ Markdown مع تحقق إلزامي من `SHA-256`.
- **٩ لغات:** العربية، الفارسية، الإنجليزية، الإسبانية، الفرنسية، الألمانية، التركية، الروسية والصينية المبسطة (دعم كامل RTL/LTR).

## التنزيل والتثبيت

حمّل أحدث إصدار من [صفحة Releases](https://github.com/SamRonin/dropshrink/releases/latest):

| النظام | المعمارية | الحزمة |
| --- | --- | --- |
| 🪟 ويندوز | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 ماك | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 لينكس | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 أندرويد | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | ملف APK لكل معمارية |

> **ملاحظة:** تستخدم معظم هواتف أندرويد الحديثة ملف `arm64.apk`. إذا كان التطبيق مثبتاً لديك، حدّثه مباشرةً عبر **الإعدادات ← التحقق من التحديثات**.

## البداية السريعة

1. أسقط ملفاتك داخل النافذة أو اخترها من المعرض/الملفات (يدعم «فتح باستخدام…» والمشاركة).
2. اختر **ضغط** أو **تحويل الصيغة** وحدد الجودة أو الصيغة المطلوبة.
3. اضغط **بدء** ثم قارن النتيجة واحفظها أو شاركها.

اختصارات سطح المكتب: `Ctrl/Cmd + O` (فتح) · `Ctrl/Cmd + ,` (الإعدادات) · `Ctrl/Cmd + L` (تبديل اللغة)

## المستندات

- [بناء FFmpeg والتحقق من الحزم](docs/ffmpeg-binaries.md)
- [الأمان](docs/security.md) · [تراخيص الطرف الثالث ومصدر GPL](THIRD_PARTY_NOTICES.md)
- [الاختبارات](docs/testing.md) · [المساهمة](CONTRIBUTING.md)

## الترخيص

شفرة DropShrink مرخصة بموجب **MIT** ([LICENSE](LICENSE)). ملفات `ffmpeg` و`ffprobe` المستقلة المرفقة تخضع لتراخيصها مفتوحة المصدر (`GPL v2+ / GPL v3+ / BSD-3-Clause`).

</div>

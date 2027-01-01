<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>فشرده‌ساز و مبدل سریع و آفلاین ویدیو، تصویر و صدا</strong><br />
  <em>Fast, offline video, image &amp; audio compressor and converter</em>
</p>

<p align="center">
  <a href="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml"><img src="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/SamRonin/dropshrink/releases"><img src="https://img.shields.io/github/v/release/SamRonin/dropshrink" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2dd4bf" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2dd4bf" alt="Platforms" />
</p>

<p align="center">
  <strong>فارسی</strong> ·
  <a href="README.en.md">English</a> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

<div dir="rtl">

**DropShrink** یک اپلیکیشن سبک و ۱۰۰٪ آفلاین برای **ویندوز، مک، لینوکس و اندروید** است که فشرده‌سازی و تبدیل فرمت ویدیو، تصویر و فایل صوتی را در چند ثانیه انجام می‌دهد — بدون اینترنت، بدون حساب کاربری و بدون ارسال هیچ فایلی به سرور.

## ویژگی‌های کلیدی

- **کاملاً آفلاین و خصوصی:** همه پردازش‌ها با موتور بهینه‌سازی‌شده **FFmpeg** روی دستگاه خودتان انجام می‌شود.
- **فشرده‌سازی و تبدیل فرمت:** پشتیبانی از ویدیو (`MP4`، `MKV`، `MOV`، `WebM`، `AVI`، `WMV`، `FLV`، `3GP` و…)، تصویر (`JPG`، `PNG`، `WebP`، `GIF`، `TIFF`، `BMP`، `AVIF`، `HEIC` و…) و صدا (`MP3`، `M4A`، `AAC`، `OGG`، `Opus`، `FLAC`، `WAV`، `WMA`، `AC3`، `AIFF`) — به‌علاوه تبدیل ویدیو به GIF و استخراج صدا.
- **حالت ساده و پیشرفته:** در حالت ساده فقط بین «متعادل»، «حجم کمتر» و «کیفیت بالاتر» انتخاب کنید؛ در حالت پیشرفته به کنترل کیفیت، حجم هدف (مگابایت)، تغییر ابعاد، کدک‌ها و پریست‌های تخصصی دسترسی دارید.
- **شتاب‌دهی سخت‌افزاری:** پشتیبانی از `NVENC`، `QSV`، `VAAPI`، `VideoToolbox` و `MediaCodec` اندروید با بازگشت خودکار به CPU در صورت خطا.
- **پیش‌نمایش و مقایسه:** اسلایدر قبل/بعد و مقایسه کنار هم برای تصویر و ویدیو، به‌همراه پخش هم‌زمان دو ویدیو و مقایسه صوتی A/B.
- **تجربه روان در موبایل و دسکتاپ:** انیمیشن ورود حرفه‌ای، تم تیره/روشن/خودکار، ذخیره خودکار در پوشه `DropShrink`، اعلان زنده و ادامه پردازش در پس‌زمینه اندروید.
- **آپدیت درون‌برنامه‌ای امن:** خلاصه تغییرات با نمایش Markdown و بررسی اجباری `SHA-256` فقط از ریلیز رسمی همین مخزن.
- **۹ زبان زنده:** فارسی، انگلیسی، عربی، اسپانیایی، فرانسوی، آلمانی، ترکی، روسی و چینی ساده (با پشتیبانی کامل RTL/LTR).

## دانلود و نصب

آخرین نسخه را از [صفحه Releases](https://github.com/SamRonin/dropshrink/releases/latest) دریافت کنید:

| سیستم‌عامل | معماری | بسته |
| --- | --- | --- |
| 🪟 ویندوز | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 مک | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 لینوکس | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 اندروید | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | APK (جدا برای هر معماری) |

> **نکته:** نسخه اندروید استاندارد برای اکثر گوشی‌های جدید `arm64.apk` است. اگر قبلاً DropShrink را نصب دارید، می‌توانید از بخش **تنظیمات ← بررسی آپدیت** به‌صورت درون‌برنامه‌ای به‌روزرسانی کنید.

## شروع سریع

1. فایل‌ها را بکشید و رها کنید یا دکمه انتخاب فایل / گالری را بزنید (پشتیبانی از «بازکردن با…» و اشتراک‌گذاری).
2. حالت **فشرده‌سازی** یا **تبدیل فرمت** و گزینه دلخواهتان را انتخاب کنید.
3. روی دکمه **شروع** بزنید و نتیجه را مقایسه، ذخیره یا به‌اشتراک بگذارید.

میانبرهای دسکتاپ: `Ctrl/Cmd + O` (انتخاب فایل) · `Ctrl/Cmd + ,` (تنظیمات) · `Ctrl/Cmd + L` (تغییر زبان)

## مستندات تکمیلی

- [ساخت و بررسی باینری‌های FFmpeg](docs/ffmpeg-binaries.md)
- [امنیت و مجوزها](docs/security.md) · [ملاحظات متن‌باز و سورس GPL](THIRD_PARTY_NOTICES.md)
- [تست‌ها و بنچمارک](docs/testing.md) · [راهنمای مشارکت](CONTRIBUTING.md)

## مجوز

کد اصلی DropShrink تحت مجوز **MIT** منتشر شده است ([LICENSE](LICENSE)). باینری‌های مستقل `ffmpeg` و `ffprobe` (که به‌صورت فرایند جداگانه اجرا می‌شوند) تحت مجوزهای متن‌باز مربوطه (`GPL v2+ / GPL v3+ / BSD-3-Clause`) عرضه می‌شوند.

</div>

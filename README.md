# SaveVault

Cari semua save game di PC, backup ke Google Drive, dan pulihkan kapan saja.

## Cara pakai
1. Buka `SaveVault.exe`. Scan pertama mengunduh database lokasi save (perlu internet).
2. **Game Saya**: klik kartu game untuk memilih, lalu klik tombol backup.
3. **Restore**: pilih game, pilih versi, tutup gamenya, lalu **Ya, pulihkan**.

Setiap backup juga disimpan di `Documents\SaveVault`. Sebelum restore, save yang sekarang
disalin ke `%LOCALAPPDATA%\SaveVault\sebelum-restore`.

## Menghubungkan Google Drive (sekali saja)
Panduan yang sama, lengkap dengan tombol link, ada di aplikasi: **Pengaturan > Hubungkan Google Drive**.
Pakai akun Google yang sama di semua langkah.

1. Buka [Personal mode](https://console.cloud.google.com/auth/overview/personal): pilih **Create a new project**,
   tipe **Desktop app**, centang Terms of Service, **Continue**, lalu **Download JSON**
   (hanya bisa diunduh di jendela itu).
2. [Aktifkan Drive API](https://console.cloud.google.com/flows/enableapi?apiid=drive.googleapis.com) di project yang sama.
3. Di SaveVault klik **Ambil dari Downloads**.
4. Klik **Hubungkan Drive** dan izinkan di browser.

Personal mode hanya bisa dipakai akun pembuatnya, tanpa verifikasi dan tanpa login hangus tiap 7 hari.
Kalau halaman itu tidak tersedia, pakai jalur **External** yang dijelaskan di bagian bawah panduan dalam aplikasi.

Sumber: [Get started with the Google Auth Platform](https://support.google.com/cloud/answer/15544987) (dicek Desember 2026).

Aplikasi hanya memakai izin `drive.file`: ia hanya bisa melihat file yang dibuatnya sendiri,
di folder `SaveVault` pada Drive-mu.

## Catatan
- Game yang tidak terdeteksi bisa ditambahkan lewat **Pengaturan > Folder manual**.
- Restore menimpa file bernama sama dan tidak menghapus file lain.
- Database lokasi save: [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) (MIT).

## Build
Butuh Rust (stable-msvc): `cargo test` lalu `cargo build --release`.

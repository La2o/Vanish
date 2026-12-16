# Vanish

**Find files that need a backup. See where to put the copies. Get your folders back if a drive fails.**

Vanish was created by [La2o](https://github.com/La2o). It runs on your Windows PC. Your files and scan results stay on your computer.

[![Latest release](https://img.shields.io/github/v/release/La2o/Vanish?style=flat&labelColor=172744&color=2069eb&label=release)](https://github.com/La2o/Vanish/releases/latest)
[![All downloads](https://img.shields.io/github/downloads/La2o/Vanish/total?style=flat&labelColor=172744&color=007f78&label=all%20downloads&displayAssetName=false)](https://github.com/La2o/Vanish/releases)
[![Latest release downloads](https://img.shields.io/github/downloads/La2o/Vanish/latest/total?style=flat&labelColor=172744&color=6446ce&label=latest%20release%20downloads&displayAssetName=false)](https://github.com/La2o/Vanish/releases/latest)
[![Support Vanish on Ko-fi](https://img.shields.io/badge/Support-Ko--fi-FF5E5B?logo=kofi&logoColor=white)](https://ko-fi.com/ygsnaffy)

## Download for Windows

| Windows 64-bit | Which one should I get? | Downloads |
| --- | --- | --- |
| [**Download Setup**](https://github.com/La2o/Vanish/releases/latest/download/Vanish-Windows-x64-Setup.exe) | Recommended. Run the installer, then open Vanish from Start. | ![Setup downloads](https://img.shields.io/github/downloads/La2o/Vanish/Vanish-Windows-x64-Setup.exe?style=flat&labelColor=172744&color=246add&label=downloads&displayAssetName=false) |
| [Portable ZIP](https://github.com/La2o/Vanish/releases/latest/download/Vanish-Windows-x64.zip) | Extract the ZIP and open `Vanish.exe` without installing. | ![ZIP downloads](https://img.shields.io/github/downloads/La2o/Vanish/Vanish-Windows-x64.zip?style=flat&labelColor=172744&color=246add&label=downloads&displayAssetName=false) |

This preview is unsigned. Windows may show a warning. [Check the download](https://github.com/La2o/Vanish/releases/latest/download/SHA256SUMS.txt) or [see all releases](https://github.com/La2o/Vanish/releases). GitHub counts each downloaded file, including repeat downloads and checksums. These counts do not measure installations or unique users.

![Vanish home screen](https://raw.githubusercontent.com/La2o/Vanish/main/docs/home.png)

## Check your files in three steps

1. Click **Check my files**. Choose a folder you care about, such as Pictures.
2. Click **Add another folder**. Choose where you keep copies, such as a folder on a USB drive.
3. Click **Start scan**. Select **At risk** to see which files have no other copy in the places you checked.

You can also choose **Try an example** to explore without scanning anything.

Vanish checks the contents, so it can recognize a photo even if you changed its name. **By drive** shows what you could lose if that drive stopped working. **By folder** also counts copies on the same drive. Those copies could disappear together if the drive fails.

## Plan a backup

Select **Plan a backup** and choose your folders. Click **Show my plan** to see which files need a copy and which drive has room. The default goal is one original and one spare on a different drive. You can give family photos priority or ask for two spares.

Choose **Save checklist** to get a list you can open in Notepad. Copy the suggested files in File Explorer, then scan again. Keep your originals and open a few backup files to make sure they work.

## See what changed

Choose **Past scans**. Open a scan to see what you had that day, or compare two scans of the same folders. Vanish points out new files, changed files, missing files and files that lost a spare copy.

The first scan reads the files. Later scans can skip reading files that appear unchanged. For a fresh check, choose **More options** and check every file again.

**Remember this scan on this PC** saves file names, locations and details used to recognize them. Turn it off for a one-time check. Saved scans stay on this PC until you remove them, even after uninstalling. Keep private file lists somewhere safe.

## Get your files back

1. Select **Recover files**. Pick a scan from before the loss, or open a trusted `.vanish` file list.
2. Add folders that may still contain copies. Select **Find matches**.
3. Choose **Restore available** to put the files into a new folder. You can also restore just one file. Vanish checks each copy and leaves existing files alone.

**A file list is a map.** It remembers names and folders. It cannot recreate missing contents. You need surviving copies. Use **Save file list for recovery** to keep a list on a separate drive in case you lose your PC.

To look around first, choose **Browse in Ghost Drive**. Open the temporary drive in File Explorer. Keep Vanish running and your drives connected. When finished, close the files and choose **Eject**. Restore anything you want to keep.

Vanish can only check files it can read. Review skipped items and keep independent backups. [Technical details, command line and build instructions](https://github.com/La2o/Vanish/blob/main/docs/technical.md).

## License and support

Personal use, noncommercial education and independent noncommercial research are free under the [Vanish Community License](LICENSE.md). Business use and paid client work require a [paid written license](COMMERCIAL.md). [Ko-fi donations](https://ko-fi.com/ygsnaffy) are optional and do not purchase commercial rights.

[Contributor agreement](CLA.md) · [Report a problem](https://github.com/La2o/Vanish/issues) · [Support on Ko-fi](https://ko-fi.com/ygsnaffy)

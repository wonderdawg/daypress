# Daypress

A pocket newspaper for VioletOS. Pick your outlets, pull down for a fresh edition, and tap a headline to read. Swipe from the left edge to go back to the same spot on the page.

<img src="phone.png" width="324" alt="Daypress front page with a lead photograph and two smaller stories">

## Reading

Open Settings at the top right to choose from 120 outlets. Daypress checks a few at a time while open. It tries to include only freely readable articles. Coverage depends on each publisher's feed and page format. Some outlets may have no qualifying articles.

Daypress saves articles and small photos on the phone for offline reading. Once you have read a few stories, For Me picks two unread stories based on your interests and one to explore.

## Permissions

- Internet lets Daypress fetch feeds, articles and photos directly from publishers and their image hosts. They can see those requests.
- Violet AI is optional. Daypress sends public headlines and short excerpts for topic labels. It ranks stories on the phone and keeps your reading history there. If you decline, local ranking still works.

## Install and build

Find Daypress in the Violet Store or see [Releases](https://github.com/wonderdawg/daypress/releases). The app package is `daypress`.

To reproduce version 1.0.0, use Python 3.11 or later and Docker with Linux ARM64 support. From a clean [VioletOS checkout](https://github.com/Immortal-Protocols/VioletOS/tree/c799856cd5b61744a4cf84bc8981c823924bb3e3) with Daypress checked out at v1.0.0 in a sibling directory, run

```sh
python3 tools/store_build.py build ../daypress --out ../daypress-release
```

The output directory must be empty. See the [Violet Store verification guide](https://github.com/Immortal-Protocols/VioletOS/blob/c799856cd5b61744a4cf84bc8981c823924bb3e3/docs/store-releases.md) for independent verification.

PT Serif is bundled under the [SIL Open Font License](src/fonts/OFL.txt). The news and photographs shown in the screenshot belong to their respective publishers and creators.

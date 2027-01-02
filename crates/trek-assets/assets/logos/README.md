# Third-party logos

The images in `light/` and `dark/` are trademarks and copyrighted artwork of their
respective owners (Anthropic, OpenAI, Google, Microsoft/GitHub, xAI, Cursor,
Figma, and others). Trek includes them only to identify which agent, provider or
connected service a thread, session or setting uses — nominative use; no
affiliation or endorsement is implied. They must not be reused as your own product's branding, and a trademark
holder may ask for its logo to be removed or replaced at any time.

`bare/` has the marks that come as an app icon without that icon's plate, for where several agents
stand together (`ui::agent_mark`).

## Where they come from

Most files are SVGs taken from [thesvg](https://github.com/glincker/thesvg) (thesvg.org), an
open library of brand icons, as it stood at the commit named in `../../LOGOS.md`. They are drawn at
the size asked, on any screen, in the brand's own colours; where an icon has a light and a dark
variant, `light/` has the one that reads on a light theme and `dark/` the one for a dark theme.

- **Licence.** thesvg's code and icon library are MIT, Copyright (c) 2025 thesvg.org:

  > Permission is hereby granted, free of charge, to any person obtaining a copy of this software
  > and associated documentation files (the "Software"), to deal in the Software without
  > restriction, including without limitation the rights to use, copy, modify, merge, publish,
  > distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
  > Software is furnished to do so, subject to the following conditions: The above copyright
  > notice and this permission notice shall be included in all copies or substantial portions of
  > the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  > IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
  > PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
  > LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
  > OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
  > DEALINGS IN THE SOFTWARE.

  Each icon also has a licence of its own in thesvg's registry. Trek takes an icon only where
  that licence lets it pass the file on in an Apache-2.0 app: CC0-1.0, MIT, Apache-2.0,
  BSD-2-Clause, BSD-3-Clause, ISC, Unlicense or CC-BY-4.0. An icon listed there as `brand-use`,
  `Trademark`, `Fair Use`, `Custom`, `Proprietary` or `Unknown`, or under a no-derivatives,
  share-alike, non-commercial or GPL-family licence, is not used. The licence of each file is in
  [`LOGOS.md`](../../LOGOS.md), with what was left as it was and why.
- **Trademarks.** A permissive licence on the file does not give anyone rights in the brand. As
  thesvg's own trademark policy says, every mark belongs to its owner, and the icons are for
  identification only.
- **Files that aren't from thesvg** are the `.png` files that remain (an agent or provider
  thesvg has no icon for, or only one the brand's own site has since replaced, or one it lists
  under a licence above). They were added before this record was kept; `LOGOS.md` names them.

## Regenerating

`script/thesvg-logos.py --thesvg <a checkout of glincker/thesvg>` reads `crates/trek-assets/thesvg.json`
(which entries take which thesvg icon) and rewrites `light/`, `dark/`, `../integrations` and
`LOGOS.md`. It checks each icon's licence before it writes anything.

# The site's paintings: sources and licences

Both paintings are in the public domain. They are two of the eight the app ships as its Paintings
backgrounds (`assets/backgrounds/SOURCES.md`).

| Name here | Artist, title, year | Collection | Image from | Licence |
|---|---|---|---|---|
| `merced.jpg` | Albert Bierstadt, Merced River, Yosemite Valley, 1866 | The Metropolitan Museum of Art, 10150 | https://www.metmuseum.org/art/collection/search/10150 (Open Access "original" file) | Public domain (Met Open Access, CC0) |
| `kauterskill.jpg` | Sanford Robinson Gifford, A Gorge in the Mountains (Kauterskill Clove), 1862 | The Metropolitan Museum of Art, 10946 | https://www.metmuseum.org/art/collection/search/10946 (Open Access "original" file) | Public domain (Met Open Access, CC0) |

Downloaded 28 December 2026. The originals are large and are not kept in the repository: put the two
files in one folder under the names above and run

    uv run --with pillow --with numpy python -I script/site/art/make_home.py THAT_FOLDER site/assets/img/art

`make_home.py` cuts each piece the pages show (the valley and its lake from the Merced painting, the
gorge from the Kauterskill one, each with a cut of its own for a phone), by day as painted and by
night graded dark (gamma, a blue cast, less saturation and a knee so a night sky keeps no glare), and
writes them as AVIF and WebP at the widths the pages ask for. Each file stays well under 1 MB.

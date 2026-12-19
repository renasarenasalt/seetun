# Publish the Seetun site on GitHub Pages (free)

This folder is the complete site: copy ALL of its contents to the root of a branch of the repository.

1. In the `renasarenasalt/seetun` repository, create a new branch (for example `gh-pages`), or use a `/docs` folder.
   Note: `docs/` already exists in the repository (architecture notes and screenshots), so a `gh-pages` branch is the cleanest option.
2. Upload `index.html`, `404.html`, `favicon.ico`, `robots.txt`, `sitemap.xml`, `.nojekyll`, `css/` and `assets/` to that branch.
3. Go to Settings > Pages > Build and deployment > Source: "Deploy from a branch", branch `gh-pages`, folder `/ (root)`. Save.
4. After a minute or two the site will be live at https://renasarenasalt.github.io/seetun/

If you rename the account or repository, or use a custom domain, replace `https://renasarenasalt.github.io/seetun/` in `index.html` (canonical, og:url, og:image, twitter:image and JSON-LD), `robots.txt` and `sitemap.xml`. In `404.html` also change the `/seetun/` base.

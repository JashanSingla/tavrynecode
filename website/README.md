# Tavryne Code Website

Landing page for Tavryne Code (`index.html` and `design.md`).

## Environments

- **Production:** https://github.com/JashanSingla/tavrynecode
- **Preview:** https://tavrynecode-website.vercel.app

The `website` branch is used for website updates and preview deployments before merging to `main`.

## Workflow

- To update the website, check out the `website` branch (`git checkout website`) and make your changes there.
- Pushing to `website` updates the preview deployment at `tavrynecode-website.vercel.app`.
- **Do not delete the `website` branch** after merging PRs to `main`. Keep it as the dedicated branch for website changes and previews.

## Local Preview

Open `website/index.html` directly in a browser, or serve the folder locally:

```bash
python3 -m http.server 8080 --directory website
```

## Google Search

After deploying, verify `https://github.com/JashanSingla/tavrynecode` in Google Search Console and submit `sitemap.xml` under **Sitemaps**. Use **URL Inspection** on the homepage to test the live URL and request indexing. The homepage declares `Tavryne Code` as its site name and identifies the editor separately as a `SoftwareApplication`. Google decides when to index the page and how to display the result.

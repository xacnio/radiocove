export function siteUrlPlugin(siteUrl) {
  return {
    name: "site-url",
    transformIndexHtml(html) {
      return html.replaceAll("__SITE_URL__", siteUrl);
    },
  };
}

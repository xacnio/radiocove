import { StrictMode } from "react";
import { LanguageProvider } from "./lib/LanguageContext.jsx";
import App from "./App.jsx";
import PrivacyPage from "./pages/PrivacyPage.jsx";
import LicensePage from "./pages/LicensePage.jsx";

const LEGAL = { privacy: PrivacyPage, license: LicensePage };

export default function Root({ page }) {
  const Legal = LEGAL[page];
  return (
    <StrictMode>
      <LanguageProvider routeLang={Legal ? undefined : page}>{Legal ? <Legal /> : <App />}</LanguageProvider>
    </StrictMode>
  );
}

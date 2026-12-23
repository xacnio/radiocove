import { useEffect } from "react";
import releaseData from "./data/releases.json";
import Header from "./components/Header.jsx";
import Hero from "./components/Hero.jsx";
import Apps from "./components/Apps.jsx";
import Features from "./components/Features.jsx";
import AndroidShowcase from "./components/AndroidShowcase.jsx";
import Download from "./components/Download.jsx";
import Changelog from "./components/Changelog.jsx";
import Footer from "./components/Footer.jsx";

export default function App() {
  const releases = releaseData.releases ?? [];
  const latestRelease = releases.find((r) => !r.prerelease) ?? releases[0] ?? null;
  const androidReleases = releaseData.androidReleases ?? [];
  const latestAndroid = androidReleases.find((r) => !r.prerelease) ?? androidReleases[0] ?? null;

  useEffect(() => {
    if (!window.location.hash) return;
    const id = window.location.hash.slice(1);
    document.getElementById(id)?.scrollIntoView();
  }, []);

  return (
    <div className="min-h-screen">
      <Header />
      <main>
        <Hero
          version={latestRelease?.tag}
          downloads={[...(latestRelease?.downloads ?? []), ...(latestAndroid?.downloads ?? [])]}
        />
        <Apps />
        <Features />
        <AndroidShowcase />
        <Download latestRelease={latestRelease} latestAndroid={latestAndroid} />
        <Changelog releases={releases} androidReleases={androidReleases} />
      </main>
      <Footer />
    </div>
  );
}

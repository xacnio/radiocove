import Header from "./Header.jsx";
import Footer from "./Footer.jsx";

export default function LegalPage({ title, doc }) {
  return (
    <div className="min-h-screen flex flex-col">
      <Header />
      <main className="flex-1 w-full">
        <div className="relative overflow-hidden border-b border-white/[0.06]">
          <div className="glow absolute inset-0 -z-10" />
          <div className="max-w-3xl mx-auto px-5 sm:px-6 pt-16 pb-12">
            <h1 className="text-4xl sm:text-5xl font-extrabold tracking-tight text-stone-50">{title}</h1>
            <p className="mt-4 text-sm text-stone-500">
              {doc.updated && <>Last updated: {doc.updated} · </>}
              This document is provided in English only.
            </p>
          </div>
        </div>
        <div className="max-w-3xl mx-auto px-5 sm:px-6 py-14">
          {doc.text ? (
            <pre className="text-sm text-stone-300 leading-relaxed whitespace-pre-wrap font-mono">{doc.text}</pre>
          ) : (
            <div
              className="text-[15px] text-stone-300 leading-relaxed
                [&_h2]:text-xl [&_h2]:font-bold [&_h2]:tracking-tight [&_h2]:text-stone-50 [&_h2]:mt-14 [&_h2]:mb-4 [&_h2]:first:mt-0
                [&_h3]:text-base [&_h3]:font-semibold [&_h3]:text-stone-100 [&_h3]:mt-8 [&_h3]:mb-3
                [&_p]:mb-5
                [&_a]:text-accent-400 [&_a]:hover:underline
                [&_strong]:text-stone-100 [&_strong]:font-semibold
                [&_code]:text-accent-300 [&_code]:bg-white/[0.05] [&_code]:px-1.5 [&_code]:py-0.5 [&_code]:rounded [&_code]:text-[13px]
                [&_ul]:list-disc [&_ul]:pl-5 [&_ul]:space-y-2 [&_ul]:mb-5 [&_li]:marker:text-stone-600
                [&_table]:block [&_table]:overflow-x-auto [&_table]:w-full [&_table]:text-sm [&_table]:my-6 [&_table]:border-collapse
                [&_th]:text-left [&_th]:font-semibold [&_th]:text-stone-200 [&_th]:py-2.5 [&_th]:px-3 [&_th]:border-b [&_th]:border-white/10 [&_th]:bg-white/[0.03]
                [&_td]:py-2.5 [&_td]:px-3 [&_td]:border-b [&_td]:border-white/[0.06] [&_td]:align-top
                [&_blockquote]:rounded-2xl [&_blockquote]:border [&_blockquote]:border-accent-500/20 [&_blockquote]:bg-accent-500/[0.05] [&_blockquote]:px-5 [&_blockquote]:py-4 [&_blockquote]:my-8 [&_blockquote_p]:mb-0"
              dangerouslySetInnerHTML={{ __html: doc.html }}
            />
          )}
        </div>
      </main>
      <Footer />
    </div>
  );
}

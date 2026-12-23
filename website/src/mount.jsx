import { createRoot, hydrateRoot } from "react-dom/client";
import "./styles.css";
import Root from "./Root.jsx";

export function mount(page) {
  const container = document.getElementById("root");
  const tree = <Root page={page} />;
  if (container.hasChildNodes()) hydrateRoot(container, tree);
  else createRoot(container).render(tree);
}

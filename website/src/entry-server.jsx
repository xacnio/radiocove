import { renderToString } from "react-dom/server";
import Root from "./Root.jsx";

export const render = (page) => renderToString(<Root page={page} />);

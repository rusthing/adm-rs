import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter, HashRouter } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { AuthProvider } from "@/auth/AuthContext";
import { ConfirmProvider, ToastProvider } from "@/components/ui/overlay";
import { App } from "@/App";
import { appConfig } from "@/app.config";
import { applyColorScheme, readColorScheme } from "@/lib/theme";
import "@/app-navigation";
import "./styles.css";

const basename = import.meta.env.BASE_URL.replace(/\/$/, "") || "/";
const useHashRouter = import.meta.env.VITE_ROUTER === "hash";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      staleTime: 10_000,
      refetchOnWindowFocus: false,
    },
  },
});

/** AuthProvider 必须用 useNavigate / useLocation 处理 401，所以放在 Router 内层。 */
const tree = (
  <QueryClientProvider client={queryClient}>
    <AuthProvider>
      <ToastProvider>
        <ConfirmProvider>
          <App />
        </ConfirmProvider>
      </ToastProvider>
    </AuthProvider>
  </QueryClientProvider>
);

// 独立站根节点带上联邦作用域类：vite-plugin-scope-utilities 把 Tailwind 工具类
// 收进了 @scope (.adm-federated)，独立入口也必须落在这个作用域内，样式才生效。
document.getElementById("root")!.classList.add("adm-federated");
// 首帧前把上次选的外观写到 #root，避免先亮后暗闪一下；联邦窗口的主题由宿主传入，不走这里。
if (appConfig.themeSwitch) applyColorScheme(readColorScheme());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {useHashRouter ? <HashRouter>{tree}</HashRouter> : <BrowserRouter basename={basename}>{tree}</BrowserRouter>}
  </StrictMode>,
);

import { useEffect, type ReactNode } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ErrorBoundary } from '@/components/error-boundary';
import { Toaster } from '@/components/ui/toaster';
import { TooltipProvider } from '@/components/ui/tooltip';
import { LangProvider } from '@/i18n';
import NotFound from '@/pages/not-found';
import Home from '@/pages/home';
import Ajuda from '@/pages/ajuda';
import GuiaOauth from '@/pages/guia-oauth';
import GuiaOauthDropbox from '@/pages/guia-oauth-dropbox';
import Privacidade from '@/pages/privacidade';
import Recursos from '@/pages/recursos';
import Versoes from '@/pages/versoes';
import {
  Route,
  Switch,
  useLocation,
  Router as WouterRouter,
} from 'wouter';

const queryClient = new QueryClient();

/** On route (pathname) change: jump to top, or to the hash target if present. */
function ScrollManager() {
  const [location] = useLocation();
  useEffect(() => {
    const hash = window.location.hash.slice(1);
    if (hash) {
      requestAnimationFrame(() => document.getElementById(decodeURIComponent(hash))?.scrollIntoView());
      return;
    }
    window.scrollTo({ top: 0, left: 0, behavior: 'instant' as ScrollBehavior });
  }, [location]);
  return null;
}

export function Router() {
  return (
    <RoutedErrorBoundary>
      <ScrollManager />
      <Switch>
        <Route path="/" component={Home} />
        <Route path="/index.html" component={Home} />
        <Route path="/ajuda" component={Ajuda} />
        <Route path="/ajuda/" component={Ajuda} />
        <Route path="/ajuda/index.html" component={Ajuda} />
        <Route path="/guia-oauth.html" component={GuiaOauth} />
        <Route path="/guia-oauth-dropbox.html" component={GuiaOauthDropbox} />
        <Route path="/privacidade.html" component={Privacidade} />
        <Route path="/recursos" component={Recursos} />
        <Route path="/recursos/" component={Recursos} />
        <Route path="/recursos/index.html" component={Recursos} />
        <Route path="/versoes" component={Versoes} />
        <Route path="/versoes/" component={Versoes} />
        <Route path="/versoes/index.html" component={Versoes} />
        <Route component={NotFound} />
      </Switch>
    </RoutedErrorBoundary>
  );
}

function RoutedErrorBoundary({ children }: { children: ReactNode }) {
  const [location] = useLocation();
  return <ErrorBoundary resetKey={location}>{children}</ErrorBoundary>;
}

function App() {
  return (
    <LangProvider>
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <WouterRouter base={import.meta.env.BASE_URL.replace(/\/$/, '')}>
          <Router />
        </WouterRouter>
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
    </LangProvider>
  );
}

export default App;

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, Link, Navigate, Route, Routes } from 'react-router-dom'
import { AuthProvider, RequireAuth, useAuth } from './lib/auth'
import AccountPage from './pages/AccountPage'
import { ForgotPasswordPage, LoginPage, ResetPasswordPage, SignupPage } from './pages/AuthPages'
import DesktopLoginPage from './pages/DesktopLoginPage'
import PricingPage from './pages/PricingPage'
import './styles.css'

function Header() {
  const { session } = useAuth()
  return (
    <header>
      <Link to="/" className="brand">StatSEM</Link>
      <nav>
        <Link to="/pricing">Pricing</Link>
        {session ? <Link to="/account">Account</Link> : <Link to="/login">Sign in</Link>}
      </nav>
    </header>
  )
}

function App() {
  return (
    <BrowserRouter>
      <AuthProvider>
        <Header />
        <main>
          <Routes>
            <Route path="/" element={<Navigate to="/pricing" replace />} />
            <Route path="/pricing" element={<PricingPage />} />
            <Route path="/login" element={<LoginPage />} />
            <Route path="/signup" element={<SignupPage />} />
            <Route path="/forgot-password" element={<ForgotPasswordPage />} />
            <Route path="/reset-password" element={<RequireAuth><ResetPasswordPage /></RequireAuth>} />
            <Route path="/account" element={<RequireAuth><AccountPage /></RequireAuth>} />
            <Route path="/desktop-login" element={<RequireAuth><DesktopLoginPage /></RequireAuth>} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </main>
      </AuthProvider>
    </BrowserRouter>
  )
}

createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>)

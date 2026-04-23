import { NavLink, Outlet } from "react-router-dom";

const links = [
  { to: "/", label: "任务总览" },
  { to: "/create", label: "新建任务" },
  { to: "/settings", label: "设置" },
];

export function AppLayout() {
  return (
    <div className="app-shell">
      <aside className="app-sidebar">
        <div className="brand-block">
          <span className="brand-kicker">M5 Bridge + UI</span>
          <h1>paperdesk</h1>
          <p>稳定读取面驱动的桌面工作台。</p>
        </div>

        <nav className="nav-list">
          {links.map((link) => (
            <NavLink
              key={link.to}
              to={link.to}
              className={({ isActive }) =>
                isActive ? "nav-link nav-link-active" : "nav-link"
              }
            >
              {link.label}
            </NavLink>
          ))}
        </nav>
      </aside>

      <main className="app-main">
        <Outlet />
      </main>
    </div>
  );
}

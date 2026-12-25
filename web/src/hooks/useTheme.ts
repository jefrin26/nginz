import { useEffect, useState } from "react";

export type Theme = "light" | "dark";

const STORAGE_KEY = "nginz-theme";

function savedTheme(): Theme | null {
  try {
    const value = localStorage.getItem(STORAGE_KEY);
    return value === "light" || value === "dark" ? value : null;
  } catch {
    return null;
  }
}

function systemTheme(): Theme {
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

/** Apply the theme before React paints, then follow the OS while no choice is saved. */
export function useTheme() {
  const [theme, setTheme] = useState<Theme>(() => {
    const initial = savedTheme() ?? systemTheme();
    document.documentElement.dataset.theme = initial;
    return initial;
  });

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem(STORAGE_KEY, theme);
    } catch {
      // The theme still applies for this session.
    }
  }, [theme]);

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: light)");
    const onChange = () => {
      if (savedTheme() === null) setTheme(media.matches ? "light" : "dark");
    };
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, []);

  const toggle = () => setTheme((value) => (value === "dark" ? "light" : "dark"));

  return { theme, toggle };
}

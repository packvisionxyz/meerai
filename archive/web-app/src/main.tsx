import { createHashHistory, RouterProvider } from "@tanstack/react-router"
import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import { router } from "@/app/router.tsx"
import "@/index.css"

const root = document.getElementById("root")
if (!root) throw new Error("Missing React root")

router.update({
  history: createHashHistory(),
})

createRoot(root).render(
  <StrictMode>
    <RouterProvider router={router} />
  </StrictMode>,
)

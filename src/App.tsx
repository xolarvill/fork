import { ApprovalPopup } from "@/windows/ApprovalPopup";
import { MainApp } from "@/windows/MainApp";

export default function App() {
  const params = new URLSearchParams(window.location.search);
  const isApprovalWindow = params.get("window") === "approval";

  if (isApprovalWindow) {
    return <ApprovalPopup />;
  }

  return <MainApp />;
}

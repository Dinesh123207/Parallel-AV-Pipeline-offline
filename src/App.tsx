import React, { useEffect, useState } from "react";
import { BrowserRouter as Router, Routes, Route } from "react-router-dom";
import Layout from "./components/Layout";
import MainContent from "./components/MainContent";
import View_Logs from "./pages/View_Logs";
import Threat_Protection from "./pages/Threat_Protection";
import Updates from "./pages/Updates";
import Report from "./pages/Report";
import AV_Details from "./pages/AV_Details";
import Analysis from "./pages/Analysis";
import Network from "./pages/Network";
import { toast, Toaster } from "sonner";
import { listen } from "@tauri-apps/api/event";
import useAppStore from "./utils/store";
import { updatePCLog } from "./utils/helper";
import { LogData } from "./utils/types";

function App() {
  const {
    scanning,
    setScanning,
    percentScanned,
    setPercentScanned,
    currScanningFolder,
    setCurrScanningFolder,
    setShowPopup,
    showPopup,
    responseTimestamp,
    setResponseTimestamp,
    isCompleted,
    setIsCompleted,
    setNetworkScanning,
    setNetworkPcScanning,
  } = useAppStore();

  interface MainContentProps {
    currScanningFolder: string;
    isCompleted: boolean;
    scanning: boolean;
    percentScanned: number;
    setPercentScanned: React.Dispatch<React.SetStateAction<number>>;
  }
  const [logData, setLogData] = useState<LogData>({ dirs: [], storage: "", uuid: "" });

  useEffect(() => {
    let disposed = false;
    let scanResetTimer: ReturnType<typeof setTimeout> | undefined;
    const unlisteners: Array<() => void> = [];

    const register = async () => {
      try {
        const u1 = await listen<{ uuid: string }>("scan_started", (event) => {
          setCurrScanningFolder(event.payload.uuid);
          setScanning(true);
          setShowPopup(event.event);
        });
        if (disposed) u1();
        else unlisteners.push(u1);

        const u2 = await listen<{ timestamp: string }>("scan_completed", (event) => {
          setResponseTimestamp(event.payload.timestamp);
          setIsCompleted(true);
          if (scanResetTimer) clearTimeout(scanResetTimer);
          scanResetTimer = setTimeout(() => {
            setScanning(false);
            setShowPopup(event.event);
          }, 2000);
        });
        if (disposed) u2();
        else unlisteners.push(u2);

        const u3 = await listen<{ name: string }>("network_scan_started", (e) => {
          setNetworkScanning(true);
          setNetworkPcScanning(e.payload.name);
          toast.message("Network Scan started.", {
            description: `Scanning of network PC (${e.payload.name}) has started.`,
            duration: 3000,
          });
        });
        if (disposed) u3();
        else unlisteners.push(u3);

        const u4 = await listen<{ pcName: string; timestamp: string }>(
          "network_scan_completed",
          (event) => {
            setNetworkScanning(false);
            updatePCLog(event.payload.pcName, event.payload.timestamp);
            toast.message("Network Scan completed.", {
              description: `Scanning of network PC (${event.payload.pcName}) completed.`,
              duration: 3000,
            });
          }
        );
        if (disposed) u4();
        else unlisteners.push(u4);
      } catch (err) {
        console.warn("Tauri event listeners unavailable (non-desktop mode):", err);
      }
    };

    void register();

    return () => {
      disposed = true;
      if (scanResetTimer) clearTimeout(scanResetTimer);
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [
    setCurrScanningFolder,
    setIsCompleted,
    setNetworkPcScanning,
    setNetworkScanning,
    setResponseTimestamp,
    setScanning,
    setShowPopup,
  ]);

  useEffect(() => {
    const ws = new WebSocket("ws://127.0.0.1:8008");

    ws.onopen = () => {
      console.log("WebSocket connection established");
    };

    ws.onmessage = (event) => {
      try {
        const data = JSON.parse(String(event.data));
        setIsCompleted(false);
        if (data?.event === "scan_started" && data?.data) {
          setCurrScanningFolder(data.data.uuid);
          setScanning(true);
          setShowPopup(data.event);
          setLogData(data.data);
        } else if (data?.event === "scan_complete") {
          setResponseTimestamp(data.timestamp);
          setIsCompleted(true);
        }
      } catch (err) {
        console.warn("Ignoring malformed WebSocket payload:", err);
      }
    };

    ws.onerror = (error) => {
      console.error("WebSocket error:", error);
    };

    ws.onclose = () => {
      console.log("WebSocket connection closed");
    };

    return () => {
      ws.close();
    };
  }, [setCurrScanningFolder, setIsCompleted, setResponseTimestamp, setScanning, setShowPopup]);

  return (
    <>
      <Router>
        <Routes>
          <Route
            path="/"
            element={
              <Layout
                scanning={scanning}
                responseTimestamp={responseTimestamp}
                showPopup={showPopup}
              />
            }
          >
            <Route
              index
              element={
                <MainContent logData={logData} />
              }
            />
            <Route path="view_logs">
              <Route
                path=""
                element={
                  <View_Logs
                    networkScanning={false}
                    scanning={scanning}
                    setSelectedTimestamp={(timestamp) => {
                      console.log("Selected timestamp:", timestamp);
                    }}
                  />
                }
              />
              <Route path=":timestamp" element={<Analysis />} />
            </Route>
            <Route path="threat_protection" element={<Threat_Protection />} />
            <Route path="updates" element={<Updates />} />
            <Route path="av_details" element={<AV_Details />} />
            <Route path="report" element={<Report />} />
            <Route path="network" element={<Network />} />
          </Route>
        </Routes>
      </Router>
      <Toaster expand={true} />
    </>
  );
}

export default App;

Add-Type -AssemblyName System.Drawing,UIAutomationClient,UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class PreviewWindow {
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, int flags);
 delegate bool Callback(IntPtr hwnd,IntPtr l);
 [DllImport("user32.dll")]static extern bool EnumWindows(Callback cb, IntPtr l);
 [DllImport("user32.dll")]static extern int GetWindowThreadProcessId(IntPtr h,out int id);
 [DllImport("user32.dll")]static extern int GetClassName(IntPtr h,System.Text.StringBuilder sb,int n);
 // A native tray session can own an 18-pixel IME window even when no timetable exists.
 public static IntPtr FindFrame(int pid) {
   IntPtr frame = IntPtr.Zero;
   EnumWindows((h,l) => {
     GetWindowThreadProcessId(h, out int id);
     if (id==pid && IsWindowVisible(h) && GetWindowRect(h, out var r) && r.Width-r.X>=630) {
        frame=h;
        return false;
     }
     return true;
   }, IntPtr.Zero);
   return frame;
 }
 public static IntPtr FindTray(int pid) {
   IntPtr tray = IntPtr.Zero;
   EnumWindows((h,l) => {
     GetWindowThreadProcessId(h, out int id);
     if (id != pid) return true;
     var name = new System.Text.StringBuilder(200);
     GetClassName(h, name, name.Capacity);
     if (name.ToString() != "tray_icon_app") return true;
     tray = h;
     return false;
   }, IntPtr.Zero);
   return tray;
 }
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out System.Drawing.Rectangle rect);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int msg,int key,int data);
}
'@ -ReferencedAssemblies System.Drawing.Primitives,System.Console

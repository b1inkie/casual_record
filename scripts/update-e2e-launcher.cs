// Test-only launcher: lower an elevated test app to medium integrity so current
// WebView2 honors its process-local CDP environment. Never change system policy.
using System;
using System.Collections;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class UpdateE2ELauncher {
    [StructLayout(LayoutKind.Sequential)] struct SID_AND_ATTRIBUTES { public IntPtr Sid; public uint Attributes; }
    [StructLayout(LayoutKind.Sequential)] struct TOKEN_MANDATORY_LABEL { public SID_AND_ATTRIBUTES Label; }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct STARTUPINFO {
        public int cb; public string lpReserved, lpDesktop, lpTitle; public int dwX,dwY,dwXSize,dwYSize,dwXCountChars,dwYCountChars,dwFillAttribute,dwFlags;
        public short wShowWindow,cbReserved2; public IntPtr lpReserved2,hStdInput,hStdOutput,hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess,hThread; public uint dwProcessId,dwThreadId; }
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool OpenProcessToken(IntPtr process,uint access,out IntPtr token);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool CreateRestrictedToken(IntPtr token,uint flags,uint disabledCount,[In] SID_AND_ATTRIBUTES[] disabled,uint deleteCount,IntPtr delete,uint restrictCount,IntPtr restrict,out IntPtr restricted);
    [DllImport("advapi32.dll",SetLastError=true,CharSet=CharSet.Unicode)] static extern bool ConvertStringSidToSid(string text,out IntPtr sid);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool SetTokenInformation(IntPtr token,int info,ref TOKEN_MANDATORY_LABEL label,int length);
    [DllImport("advapi32.dll")] static extern int GetLengthSid(IntPtr sid);
    [DllImport("advapi32.dll",SetLastError=true,CharSet=CharSet.Unicode)] static extern bool CreateProcessWithTokenW(IntPtr token,uint logon,string app,StringBuilder command,uint flags,IntPtr environment,string cwd,ref STARTUPINFO startup,out PROCESS_INFORMATION info);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle,uint timeout);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process,out uint code);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr memory);
    static void Check(bool ok,string operation) { if(!ok)throw new Win32Exception(Marshal.GetLastWin32Error(),operation); }
    public static int Main(string[] args) {
        IntPtr token=IntPtr.Zero,restricted=IntPtr.Zero,admin=IntPtr.Zero,medium=IntPtr.Zero,env=IntPtr.Zero;
        try {
            if(args.Length!=1)throw new ArgumentException("Expected exactly one test EXE path");
            string app=Path.GetFullPath(args[0]);
            if(!app.Replace('\\','/').Contains("/release/qa/update-e2e/app/"))throw new ArgumentException("Refusing to launch outside isolated update test app directory");
            Check(OpenProcessToken(Process.GetCurrentProcess().Handle,0x000F01FF,out token),"OpenProcessToken");
            Check(ConvertStringSidToSid("S-1-5-32-544",out admin),"Administrators SID");
            var disabled=new[]{new SID_AND_ATTRIBUTES{Sid=admin,Attributes=0}};
            Check(CreateRestrictedToken(token,1,1,disabled,0,IntPtr.Zero,0,IntPtr.Zero,out restricted),"CreateRestrictedToken");
            Check(ConvertStringSidToSid("S-1-16-8192",out medium),"Medium integrity SID");
            var label=new TOKEN_MANDATORY_LABEL{Label=new SID_AND_ATTRIBUTES{Sid=medium,Attributes=0x20}};
            Check(SetTokenInformation(restricted,25,ref label,Marshal.SizeOf(typeof(TOKEN_MANDATORY_LABEL))+GetLengthSid(medium)),"Set medium integrity");
            var values=new System.Collections.Generic.SortedDictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            foreach(DictionaryEntry item in Environment.GetEnvironmentVariables())values[(string)item.Key]=(string)item.Value;
            var block=new StringBuilder();foreach(var item in values)block.Append(item.Key).Append('=').Append(item.Value).Append('\0');block.Append('\0');
            env=Marshal.StringToHGlobalUni(block.ToString());
            var startup=new STARTUPINFO{cb=Marshal.SizeOf(typeof(STARTUPINFO)),lpDesktop="winsta0\\default"};PROCESS_INFORMATION info;
            Check(CreateProcessWithTokenW(restricted,0,app,new StringBuilder("\""+app+"\""),0x400,env,Path.GetDirectoryName(app),ref startup,out info),"Start non-elevated isolated app");
            CloseHandle(info.hThread);
            Console.WriteLine(info.dwProcessId);Console.Out.Flush();
            WaitForSingleObject(info.hProcess,0xffffffff);uint code;GetExitCodeProcess(info.hProcess,out code);CloseHandle(info.hProcess);
            Console.Error.WriteLine("Native app exit: "+code);return code==0?0:1;
        }catch(Exception error){Console.Error.WriteLine(error.ToString());return 1;}
        finally{if(env!=IntPtr.Zero)Marshal.FreeHGlobal(env);if(medium!=IntPtr.Zero)LocalFree(medium);if(admin!=IntPtr.Zero)LocalFree(admin);if(restricted!=IntPtr.Zero)CloseHandle(restricted);if(token!=IntPtr.Zero)CloseHandle(token);}
    }
}

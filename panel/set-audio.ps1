param([string]$id)
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
[Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IPol { int a(); int b(); int c(); int d(); int e(); int f(); int g(); int h(); int i(); int j(); int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role); }
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")] class Pol {}
public static class P { public static void Set(string id){ var p=(IPol)(new Pol()); for(int r=0;r<3;r++) Marshal.ThrowExceptionForHR(p.SetDefaultEndpoint(id,r)); } }
"@
[P]::Set($id)

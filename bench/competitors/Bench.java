// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
import net.sf.saxon.s9api.*;
import javax.xml.transform.stream.StreamSource;
import java.io.*;
import java.nio.file.*;
import java.util.*;
public class Bench {
  static Processor proc = new Processor(false);
  static DocumentBuilder db=proc.newDocumentBuilder();
  static XsltExecutable[] styles=new XsltExecutable[2];
  static XdmNode[] validate(byte[] xml) throws Exception {
    XdmNode doc = db.build(new StreamSource(new ByteArrayInputStream(xml)));
    XdmNode[] results=new XdmNode[2];
    for(int i=0;i<2;i++){
      XsltTransformer tr=styles[i].load();
      tr.setInitialContextNode(doc);
      XdmDestination dest=new XdmDestination();
      tr.setDestination(dest);
      tr.transform();
      results[i]=dest.getXdmNode();
    }
    return results;
  }
  public static void main(String[] args) throws Exception {
    XsltCompiler c=proc.newXsltCompiler();
    styles[0]=c.compile(new StreamSource(new File("CEN.xsl")));
    styles[1]=c.compile(new StreamSource(new File("PEPPOL.xsl")));
    byte[][] data=new byte[100][];
    XPathExecutable query=proc.newXPathCompiler().compile("//*[local-name()='failed-assert' or local-name()='successful-report']");
    try(PrintWriter out=new PrintWriter("he.tsv")){
      for(int i=0;i<100;i++){
        data[i]=Files.readAllBytes(Path.of(String.format("xml/%03d.xml",i)));
        Set<String> err=new TreeSet<>(),warn=new TreeSet<>();
        for(XdmNode node:validate(data[i])){
          XPathSelector q=query.load(); q.setContextItem(node);
          for(XdmItem it:q){
            XdmNode e=(XdmNode)it;
            String flag=e.getAttributeValue(new QName("flag")), id=e.getAttributeValue(new QName("id"));
            ("warning".equals(flag)||"info".equals(flag)?warn:err).add(id==null||id.isEmpty()?"(anonymous)":id);
          }
        }
        out.println(i+"\t"+(err.isEmpty()?"PASS":"FAIL")+"\t"+String.join(" | ",err)+"\t"+String.join(" | ",warn));
      }
    }
    int n=100*Integer.parseInt(args[0]);if (n == 0) return; long[] times=new long[n]; int used=0;
    long start=System.nanoTime();
    for(int i=0;i<n;i++){
      long t=System.nanoTime(); used+=validate(data[i%100]).length; times[i]=System.nanoTime()-t;
    }
    double sec=(System.nanoTime()-start)/1e9;
    Arrays.sort(times);
    System.out.printf(Locale.ROOT,"1276,%d,%d,%d,%.2f,%d%n",times[n/2-1],times[n*95/100-1],times[n*99/100-1],n/sec,used);
  }
}

import sqlite3, os
R=('base','stats','utils','methods','graphics','grDevices','datasets','tools','parallel','grid','compiler','splines','stats4','tcltk'); ph=','.join('?'*len(R))
PAT="n_bare_t_f n_one_to_length n_class_equals n_vector_op_in_condition n_eval_parse n_library_in_function".split()
db=sqlite3.connect('d/cran/cran-code-metrics.db'); q=lambda s,*a: db.execute(s,a).fetchall()
def sizes(eco,cur):
    rows=q(f"select package,called_package,function,calls from {eco}_external_calls where called_package not in ({ph})",*R)
    print(eco,'rows outside R',len(rows)); p=f'd/{eco}-u.db'; t=sqlite3.connect(p); t.execute("create table a(package,cp,fn,calls)"); t.executemany("insert into a values(?,?,?,?)",rows); t.execute("create index i on a(cp,fn)"); t.execute("create index j on a(package)"); t.commit(); print('  size MB with two indexes',round(os.path.getsize(p)/1048576,1))
db.execute("attach 'd/feed/feed.db' as f")
db.execute("create temp table live as select name from f.packages where coalesce(is_archived,0)=0"); db.execute("create index temp.l on live(name)")
rows=q(f"select count(*) from cran_external_calls e join live on live.name=e.package where called_package not in ({ph})",*R); print('cran current rows outside R',rows)
sizes('cran',1)
db.execute("create temp table fr as select * from (select package,version,released,loc_r,n_fns_r,"+','.join(PAT)+",row_number() over(partition by package order by released,version) k from cran_code_summary where released>='2012') where k=1")
print('NOTE k=1 within 2012+; packages first seen before 2012 are excluded below')
db.execute("delete from fr where package in (select package from cran_code_summary where released<'2012')")
sh=lambda w,g: q(f"select {g} g,count(*),round(avg(loc_r)),"+','.join(f"round(100.0*sum({c}>0)/count({c}),1)" for c in PAT)+f" from fr where {w} group by g")
print('\nfirst releases by year: n, mean R lines,',PAT); [print(*r) for r in sh('1','substr(released,1,4)')]
med=lambda y: (lambda v: v[len(v)//2] if v else None)(sorted(r[0] for r in q("select loc_r from fr where substr(released,1,4)=? and loc_r is not null",y)))
print('median R lines',[(y,med(str(y))) for y in range(2015,2027)])
for lo,hi in ((0,200),(200,500),(500,1000),(1000,3000),(3000,10**9)):
    print(f'\n-- first releases with {lo} to {hi} lines of R'); [print(*r) for r in sh(f"loc_r>={lo} and loc_r<{hi} and released>='2019'",'substr(released,1,4)')]
print('\nby month since 2025, first releases'); [print(*r) for r in sh("released>='2025'",'substr(released,1,7)')]
print('\nper 1,000 lines of R, all first releases of the year'); [print(*r) for r in q("select substr(released,1,4),"+','.join(f"round(1000.0*sum({c})/sum(loc_r),3)" for c in PAT)+" from fr where n_bare_t_f is not null and released>='2015' group by 1")]
print('\nsame packages over time: packages with a release in 2024 and in 2026, last of each year');
db.execute("create temp table yr as select * from (select package,substr(released,1,4) y,"+','.join(PAT)+",row_number() over(partition by package,substr(released,1,4) order by released desc,version desc) k from cran_code_summary where released>='2024') where k=1")
print(q("select count(*),"+','.join(f"round(100.0*avg(a.{c}>0),1),round(100.0*avg(b.{c}>0),1)" for c in PAT)+" from yr a join yr b on a.package=b.package and a.y='2024' and b.y='2026'"))
db=sqlite3.connect('d/bioc/bioc-code-metrics.db'); sizes('bioc',1)

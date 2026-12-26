import sqlite3, json, glob, os, collections as C
PAT="n_bare_t_f n_one_to_length n_library_in_function n_equals_na n_class_equals n_vector_op_in_condition n_absolute_paths n_download_without_mode n_eval_parse n_shell_paste n_setenv n_internal_function".split()
HAS="n_shiny_apps n_htmlwidgets n_rmarkdown_templates n_quarto_extensions n_rstudio_addins n_stan_files n_java_files n_python_files n_exec_scripts".split()
feed=[f for f in glob.glob('d/feed/*.db') if sqlite3.connect(f).execute("select 1 from sqlite_master where name='packages'").fetchone()]
print('feed',feed)
for eco,path in (('cran','d/cran/cran-code-metrics.db'),('bioc','d/bioc/bioc-code-metrics.db')):
    db=sqlite3.connect(path); q=lambda s,*a: db.execute(s,a).fetchall()
    print('\n#########',eco)
    if eco=='cran':
        db.execute("attach ? as f",(feed[0],)); print('packages cols',[r[1] for r in q("pragma f.table_info(packages)")])
        db.execute("create temp table cur as select s.* from cran_code_summary s join (select package,max(released||' '||printf('%09d',rowid)) k from cran_code_summary where released is not null group by package) m on m.package=s.package and m.k=s.released||' '||printf('%09d',s.rowid) join f.packages p on p.name=s.package and coalesce(p.is_archived,0)=0")
        print('feed current',q("select count(*) from f.packages where coalesce(is_archived,0)=0")[0])
    else:
        db.execute("create temp table cur as select s.* from bioc_code_summary s join (select package,max(rowid) r from bioc_code_summary group by package) m on m.r=s.rowid")
    db.execute("create index temp.ci on cur(package)")
    n=q("select count(*),count(distinct package),count(n_external_calls) from cur")[0]; print('current rows, packages, read',n)
    N=n[2]
    print('\n== share of current packages with one, and how many in those')
    for c in PAT+HAS:
        v=sorted(r[0] for r in q(f"select {c} from cur where {c}>0"))
        m=len(v); print(f"{c:28} {m:6} {100*m/N:6.2f}%  median {v[m//2] if m else 0} p90 {v[int(m*.9)] if m else 0} max {v[-1] if m else 0}")
    if eco=='cran':
        print('\n== releases by year: share with at least one')
        print('year releases '+' '.join(c[2:] for c in PAT))
        for r in q("select substr(released,1,4) y,count(*),"+",".join(f"round(100.0*sum({c}>0)/count({c}),1)" for c in PAT)+" from cran_code_summary where released>='1998' group by y"): print(*r)
        print('\n== the same, first releases only')
        for r in q("select substr(released,1,4) y,count(*),"+",".join(f"round(100.0*sum({c}>0)/count({c}),1)" for c in PAT)+" from (select *, row_number() over(partition by package order by released,version) k from cran_code_summary where released>='1998') where k=1 group by y"): print(*r)
        print('\n== what ships, by year of release'); print('year '+' '.join(c[2:] for c in HAS))
        for r in q("select substr(released,1,4) y,"+",".join(f"round(100.0*sum({c}>0)/count({c}),2)" for c in HAS)+" from cran_code_summary where released>='1998' group by y"): print(*r)
    print('\n== external calls'); T=f"{eco}_external_calls"; print('cols',[r[1] for r in q(f"pragma table_info({T})")])
    db.execute(f"create temp table x as select e.package,e.called_package cp,e.function fn,e.calls from {T} e join (select package from cur) c on c.package=e.package")
    db.execute("create index temp.xi on x(cp,fn)")
    print('rows all',q(f"select count(*) from {T}")[0],'rows current',q("select count(*) from x")[0],'pairs',q("select count(*) from (select distinct cp,fn from x where cp is not null)")[0],'called packages',q("select count(distinct cp) from x")[0],'caller-called pairs',q("select count(*) from (select distinct package,cp from x where cp is not null)")[0])
    db.execute("create temp table u as select cp,fn,count(distinct package) p,sum(calls) c from x where cp is not null group by cp,fn")
    print('pairs by number of calling packages', q("select case when p=1 then '1' when p<5 then '2-4' when p<20 then '5-19' when p<100 then '20-99' else '100+' end b,count(*) from u group by b"))
    R=('base','stats','utils','methods','graphics','grDevices','datasets','tools','parallel','grid','compiler','splines','stats4','tcltk')
    ph=','.join('?'*len(R))
    print('\ntop functions outside R'); [print('  ',*r) for r in q(f"select cp||'::'||fn,p,c from u where cp not in ({ph}) order by p desc limit 40",*R)]
    print('\ntop functions of base'); [print('  ',*r) for r in q("select fn,p,c from u where cp='base' order by p desc limit 30")]
    print('\ntop functions of R\'s other packages'); [print('  ',*r) for r in q(f"select cp||'::'||fn,p,c from u where cp<>'base' and cp in ({ph}) order by p desc limit 40",*R)]
    print('\nmost called packages: callers, functions of theirs that are called'); [print('  ',*r) for r in q("select cp,count(distinct package),count(distinct fn),sum(calls) from x where cp is not null group by cp order by 2 desc limit 40")]
    d=sorted(r[0] for r in q(f"select count(*) from x where cp is not null and cp not in ({ph}) group by package,cp",*R)); m=len(d)
    print('\nfunctions used of one dependency (outside R): pairs',m,'one only %.1f%%'%(100*sum(1 for i in d if i==1)/m),'median',d[m//2],'p90',d[int(m*.9)],'max',d[-1])
    print('\n== declared imports without a call seen'); 
    ex=q("select package,imports,depends,import_from,imports_whole from cur where imports is not null limit 4"); print([[str(z)[:220] for z in e] for e in ex])
    called=C.defaultdict(set); [called[a].add(b) for a,b in q("select distinct package,cp from x where cp is not null")]
    unk=dict(q("select package,n_external_calls_unknown from cur"))
    def names(s):
        if not s: return []
        try:
            j=json.loads(s); j=[j] if isinstance(j,str) else j; j=list(j) if not isinstance(j,dict) else list(j)
            return [ (i if isinstance(i,str) else (i.get('package') or i.get('name') or '')) .split('(')[0].strip() for i in j]
        except Exception: return [t.split('(')[0].strip() for t in s.split(',') if t.strip()]
    tot=no=sure=0; who=C.Counter(); pk=set(); pk2=set()
    whole={a:set(names(b)) for a,b in q("select package,imports_whole from cur")} 
    for a,b in q("select package,imports from cur where n_external_calls is not null"):
        for i in names(b):
            if not i or i=='R': continue
            tot+=1
            if i not in called[a]:
                no+=1; who[i]+=1; pk.add(a)
                if not unk.get(a): sure+=1; pk2.add(a)
    print('declared imports',tot,'no call seen',no,'of those in packages without unknown calls',sure,'packages',len(pk),len(pk2)); print(who.most_common(30))
    print('\n== size of site tables'); p=f'd/{eco}-t.db'; t=sqlite3.connect(p)
    def size(ddl,rows,idx=None):
        t.execute(ddl); nme=ddl.split()[2]; t.executemany(f"insert into {nme} values("+','.join('?'*len(rows[0]))+")",rows)
        if idx: t.execute(idx)
        t.commit(); s=os.path.getsize(p); t.execute(f"drop table {nme}"); t.commit(); t.execute('vacuum'); return len(rows),round(s/1048576,1)
    print('all rows as they are (package,called,function,calls), index on called+function', size("create table a_all (package,cp,fn,calls)",q("select package,cp,fn,calls from x"),"create index ia on a_all(cp,fn)"))
    print('per called function: packages, calls', size("create table a_fn (cp,fn,p,c)",q("select cp,fn,p,c from u"),"create index ib on a_fn(cp)"))
    print('per caller and called package: functions, calls', size("create table a_pair (package,cp,f,c)",q("select package,cp,count(*),sum(calls) from x group by package,cp"),"create index ic on a_pair(package)"))
    J=C.defaultdict(dict)
    for a,b,f,c in q("select package,cp,fn,calls from x where cp is not null"): J[a].setdefault(b,{})[f]=c
    print('per caller one JSON', size("create table a_json (package primary key,j)",[(a,json.dumps(j,separators=(',',':'))) for a,j in J.items()]), 'largest', max(len(json.dumps(j)) for j in J.values()))
    print('\n== examples')
    for a in ('ggplot2','data.table','testthat') if eco=='cran' else ('limma','SummarizedExperiment'):
        print(a,'calls',[(b,len(f),sum(f.values())) for b,f in sorted(J[a].items(),key=lambda z:-sum(z[1].values()))][:14]); print('   called by', q("select fn,p,c from u where cp=? order by p desc limit 12",a), q("select count(distinct package) from x where cp=?",a))
